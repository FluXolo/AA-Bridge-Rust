package dev.caraalink.aa

import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import androidx.core.content.ContextCompat
import dev.caraalink.diagnostics.DiagnosticLogger
import dev.caraalink.nativebridge.NativeBridge
import dev.caraalink.settings.AppSettings
import org.json.JSONObject
import rikka.shizuku.Shizuku
import rikka.shizuku.ShizukuRemoteProcess
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.util.Collections
import java.util.concurrent.TimeUnit

/**
 * Starts Android Auto's developer head unit server when a car connects and stops
 * it after the phone disconnects, and installs verified GitHub updates via Shizuku.
 *
 * Opt-in (Settings, off by default). Every command uses fixed allowlisted system
 * binaries executed directly via Shizuku without a shell, and UI dumps are parsed
 * and validated in Rust (`bridge_core::head_unit_ui`).
 */
object HeadUnitAutoStart {
    private const val AA_PACKAGE = "com.google.android.projection.gearhead"
    private const val SERVICE_SIMPLE_NAME = "DeveloperHeadUnitNetworkService"
    private val CLASS_NAME = Regex("^[A-Za-z_][A-Za-z0-9_]*(\\.[A-Za-z_][A-Za-z0-9_$]*)+$")
    const val PERMISSION_REQUEST_CODE = 6767
    private const val COMMAND_TIMEOUT_MS = 10_000L
    private const val LISTEN_WAIT_MS = 6_000L
    private const val STOP_DELAY_MS = 5_000L
    private const val MAX_OUTPUT = 1_000_000
    private const val SHIZUKU_WAIT_MS = 10_000L
    private const val INSTALL_TIMEOUT_MS = 180_000L
    private const val MAX_REOPENS = 2

    enum class Status { OFF, NO_ANDROID_AUTO, SHIZUKU_NOT_RUNNING, SHIZUKU_TOO_OLD, NEEDS_PERMISSION, READY }

    private val main by lazy { Handler(Looper.getMainLooper()) }
    private val sessions = Collections.synchronizedSet(HashSet<Any>())
    @Volatile private var pendingStop: Runnable? = null
    @Volatile private var unlockReceiver: BroadcastReceiver? = null
    private val running = Any()

    fun enabled(context: Context): Boolean = AppSettings.shizukuAutoStart(context)

    fun status(context: Context): Status = when {
        !enabled(context) -> Status.OFF
        !aaInstalled(context) -> Status.NO_ANDROID_AUTO
        !shizukuAlive() -> Status.SHIZUKU_NOT_RUNNING
        Shizuku.isPreV11() -> Status.SHIZUKU_TOO_OLD
        !shizukuGranted() -> Status.NEEDS_PERMISSION
        else -> Status.READY
    }

    fun requestPermission(): Boolean {
        if (!shizukuAlive() || Shizuku.isPreV11() || shizukuGranted()) return false
        return runCatching { Shizuku.requestPermission(PERMISSION_REQUEST_CODE) }.isSuccess
    }

    fun start(context: Context): Boolean {
        cancelStop()
        if (!enabled(context)) return false
        if (AndroidAutoServer.isRunning()) return true
        val app = context.applicationContext
        val log = DiagnosticLogger(app, "hu-autostart")
        if (!shizukuAlive()) {
            log.log("waiting for Shizuku's binder")
            val until = System.currentTimeMillis() + SHIZUKU_WAIT_MS
            while (!shizukuAlive() && System.currentTimeMillis() < until) Thread.sleep(200)
        }
        if (!shizukuReady()) {
            log.log("Shizuku not ready (${status(app)}) -- leaving server to driver")
            return false
        }
        log.log("Shizuku uid=${runCatching { Shizuku.getUid() }.getOrNull()}")
        if (startService(app, log)) return true
        if (locked(app)) {
            log.log("phone locked -- will start head unit server once unlocked")
            main.post { startAfterUnlock(app) }
            return false
        }
        return startByTapping(app, log)
    }

    private fun startService(context: Context, log: DiagnosticLogger): Boolean {
        if (runCatching { Shizuku.getUid() }.getOrNull() != 0) return false
        val service = component(context) ?: return false
        for (verb in listOf(Cmd.Verb.STARTSERVICE, Cmd.Verb.START_FOREGROUND_SERVICE)) {
            log.log("am $verb -> ${run(Cmd.serviceCommand(verb, service))}")
            if (waitForServer()) {
                log.log("server listening (root service start)")
                return true
            }
        }
        return false
    }

    private fun startByTapping(context: Context, log: DiagnosticLogger): Boolean = synchronized(running) {
        if (AndroidAutoServer.isRunning()) true else tapStart(context, log)
    }

    private fun tapStart(context: Context, log: DiagnosticLogger): Boolean {
        val power = context.getSystemService(PowerManager::class.java)
        if (power?.isInteractive == false) log.log("wake -> ${run(Cmd.key(Cmd.Key.WAKEUP))}")
        log.log("dismiss keyguard -> ${run(Cmd.dismissKeyguard())}")
        log.log("open AA settings -> ${run(Cmd.openAaSettings()).take(200)}")
        var tapped = false
        var menuOpened = false
        var reopens = 0
        var aaShowing = false
        try {
            for (attempt in 1..10) {
                Thread.sleep(if (attempt == 1) 700 else 400)
                val dump = dumpScreen()
                val decisionJson = NativeBridge.inspectHeadUnitUiJson(dump, !menuOpened)
                val dec = JSONObject(decisionJson)
                aaShowing = dec.optBoolean("aaInFront", false)
                val nodeCount = dec.optInt("nodeCount", 0)
                if (!aaShowing) {
                    val pkgs = dec.optJSONArray("seenPackages")?.let { arr ->
                        (0 until arr.length()).map { arr.optString(it) }
                    }.orEmpty()
                    val why = if (nodeCount == 0) dump.take(300) else pkgs.toString()
                    log.log("attempt $attempt: Android Auto not in front ($nodeCount nodes): $why")
                    if (nodeCount > 0 && reopens < MAX_REOPENS) {
                        reopens++
                        menuOpened = false
                        log.log("reopen AA settings ($reopens/$MAX_REOPENS) -> ${run(Cmd.openAaSettings()).take(200)}")
                        Thread.sleep(1_500)
                    }
                    continue
                }
                when (dec.optString("action")) {
                    "already_running" -> {
                        log.log("menu says Stop head unit server -- already running")
                        break
                    }
                    "tap_start" -> {
                        val x = dec.optInt("tapX")
                        val y = dec.optInt("tapY")
                        val where = dec.optString("tapWhere")
                        log.log("tap Start head unit server at $where -> ${run(Cmd.tap(x, y))}")
                        tapped = true
                        break
                    }
                    "tap_overflow" -> {
                        val x = dec.optInt("tapX")
                        val y = dec.optInt("tapY")
                        val where = dec.optString("tapWhere")
                        log.log("attempt $attempt: open menu at $where -> ${run(Cmd.tap(x, y))}")
                        menuOpened = true
                    }
                    else -> if (!menuOpened) {
                        log.log("attempt $attempt: no menu button found -- trying menu key -> ${run(Cmd.key(Cmd.Key.MENU))}")
                        menuOpened = true
                    } else {
                        val labels = dec.optJSONArray("aaLabels")?.let { arr ->
                            (0 until arr.length()).map { arr.optString(it) }
                        }.orEmpty()
                        log.log("attempt $attempt: no Start head unit server on screen: $labels")
                    }
                }
            }
            val up = tapped && waitForServer()
            log.log("tap start ${if (up) "worked" else "did not start the server"} (tapped=$tapped)")
            return up || AndroidAutoServer.isRunning()
        } finally {
            if (aaShowing) {
                Thread({
                    Thread.sleep(300)
                    log.log("back -> ${run(Cmd.key(Cmd.Key.BACK))}")
                }, "hu-autostart-back").start()
            }
        }
    }

    private fun startAfterUnlock(app: Context) {
        if (unlockReceiver != null) return
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context, intent: Intent) {
                clearUnlockWait(app)
                Thread({
                    if (enabled(app) && !AndroidAutoServer.isRunning() && shizukuReady()) {
                        startByTapping(app, DiagnosticLogger(app, "hu-autostart"))
                    }
                }, "hu-autostart-unlock").start()
            }
        }
        unlockReceiver = receiver
        ContextCompat.registerReceiver(
            app, receiver, IntentFilter(Intent.ACTION_USER_PRESENT), ContextCompat.RECEIVER_NOT_EXPORTED,
        )
    }

    private fun clearUnlockWait(app: Context) {
        val r = unlockReceiver ?: return
        unlockReceiver = null
        runCatching { app.unregisterReceiver(r) }
    }

    fun carConnected(session: Any) {
        sessions += session
        cancelStop()
    }

    fun carGone(context: Context, session: Any, stopServer: Boolean) {
        val wasOpen = sessions.remove(session)
        val app = context.applicationContext
        if (sessions.isEmpty()) main.post { clearUnlockWait(app) }
        if (!wasOpen || !stopServer || !enabled(app) || sessions.isNotEmpty()) return
        val delaySec = AppSettings.shizukuStopDelaySec(app)
        if (delaySec < 0) {
            DiagnosticLogger(app, "hu-autostart").log("carGone: keeping AA server running (delay=never)")
            return
        }
        val delayMs = delaySec * 1_000L
        runCatching {
            app.getSystemService(PowerManager::class.java)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "rustaabridge:hu-autostop")
                .acquire(minOf(delayMs + 10_000L, 70_000L))
        }
        val stop = Runnable {
            pendingStop = null
            Thread({ stopNow(app) }, "hu-autostop").start()
        }
        cancelStop()
        pendingStop = stop
        main.postDelayed(stop, delayMs)
    }

    private fun cancelStop() {
        pendingStop?.let(main::removeCallbacks)
        pendingStop = null
    }

    private fun stopNow(context: Context) = synchronized(running) {
        val log = DiagnosticLogger(context, "hu-autostart")
        when {
            sessions.isNotEmpty() -> log.log("car is back -- leaving head unit server on")
            !AndroidAutoServer.isRunning() -> log.log("head unit server already off")
            !shizukuReady() -> log.log("Shizuku gone -- can't stop head unit server")
            else -> {
                log.log("am force-stop $AA_PACKAGE -> ${run(Cmd.forceStopAa())}")
                Thread.sleep(1_500)
                log.log("head unit server stopped: ${!AndroidAutoServer.isRunning()}")
            }
        }
    }

    private fun waitForServer(): Boolean {
        val until = System.currentTimeMillis() + LISTEN_WAIT_MS
        while (System.currentTimeMillis() < until) {
            if (AndroidAutoServer.isRunning()) return true
            Thread.sleep(300)
        }
        return AndroidAutoServer.isRunning()
    }

    private fun locked(context: Context): Boolean =
        context.getSystemService(KeyguardManager::class.java)?.isDeviceLocked == true

    private fun component(context: Context): ComponentName? {
        val services = runCatching {
            @Suppress("DEPRECATION")
            context.packageManager.getPackageInfo(AA_PACKAGE, PackageManager.GET_SERVICES).services
        }.getOrNull().orEmpty()
        val match = services.firstOrNull { it.name.substringAfterLast('.') == SERVICE_SIMPLE_NAME }
            ?: return null
        return if (isSafeServiceName(match.name)) ComponentName(AA_PACKAGE, match.name) else null
    }

    fun isSafeServiceName(name: String): Boolean = CLASS_NAME.matches(name)

    private fun aaInstalled(context: Context): Boolean =
        runCatching { context.packageManager.getPackageInfo(AA_PACKAGE, 0) }.isSuccess

    private fun shizukuAlive(): Boolean = runCatching { Shizuku.pingBinder() }.getOrDefault(false)

    private fun shizukuGranted(): Boolean =
        runCatching { Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED }.getOrDefault(false)

    private fun shizukuReady(): Boolean = shizukuAlive() && !Shizuku.isPreV11() && shizukuGranted()

    fun shizukuInstallReady(context: Context): Boolean = enabled(context) && shizukuReady()

    /** Streams a verified GitHub APK into `pm install -r -S <size>` (never via shell). */
    fun installApk(context: Context, apk: File): String {
        if (!shizukuInstallReady(context)) return "Shizuku install not enabled or not ready"
        if (!apk.exists() || apk.length() <= 0) return "APK missing"
        return run(Cmd.installFromStdin(apk.length()), apk)
    }

    private fun dumpScreen(): String = try {
        run(Cmd.dumpUi())
        run(Cmd.readDump())
    } finally {
        run(Cmd.deleteDump())
    }

    class Cmd private constructor(val argv: List<String>) {
        enum class Verb(val arg: String) {
            STARTSERVICE("startservice"),
            START_FOREGROUND_SERVICE("start-foreground-service"),
        }

        enum class Key(val code: String) {
            BACK("4"),
            MENU("82"),
            WAKEUP("224"),
        }

        companion object {
            private const val AM = "/system/bin/am"
            private const val INPUT = "/system/bin/input"
            private const val UIAUTOMATOR = "/system/bin/uiautomator"
            private const val PHONE_DISPLAY = "0"
            private const val CAT = "/system/bin/cat"
            private const val PM = "/system/bin/pm"
            private const val WM = "/system/bin/wm"
            private const val RM = "/system/bin/rm"
            private const val DUMP_FILE = "/data/local/tmp/rustaabridge-ui.xml"

            fun serviceCommand(verb: Verb, service: ComponentName): Cmd {
                require(service.packageName == AA_PACKAGE && isSafeServiceName(service.className))
                return Cmd(listOf(AM, verb.arg, "-n", service.flattenToString()))
            }

            fun openAaSettings() = Cmd(listOf(AM, "start", "-a", "$AA_PACKAGE.SETTINGS", "-p", AA_PACKAGE))
            fun dismissKeyguard() = Cmd(listOf(WM, "dismiss-keyguard"))
            fun forceStopAa() = Cmd(listOf(AM, "force-stop", AA_PACKAGE))
            fun key(key: Key) = Cmd(listOf(INPUT, "-d", PHONE_DISPLAY, "keyevent", key.code))
            fun tap(x: Int, y: Int): Cmd {
                require(x in 0..20_000 && y in 0..20_000)
                return Cmd(listOf(INPUT, "-d", PHONE_DISPLAY, "tap", x.toString(), y.toString()))
            }

            fun installFromStdin(size: Long): Cmd {
                require(size in 1..(200L * 1024 * 1024))
                return Cmd(listOf(PM, "install", "-r", "-S", size.toString()))
            }

            fun dumpUi() = Cmd(listOf(UIAUTOMATOR, "dump", DUMP_FILE))
            fun readDump() = Cmd(listOf(CAT, DUMP_FILE))
            fun deleteDump() = Cmd(listOf(RM, "-f", DUMP_FILE))
        }
    }

    private fun run(cmd: Cmd, stdin: File? = null): String = runCatching {
        val newProcess = Shizuku::class.java.getDeclaredMethod(
            "newProcess", Array<String>::class.java, Array<String>::class.java, String::class.java,
        ).apply { isAccessible = true }
        val process = newProcess.invoke(null, cmd.argv.toTypedArray(), null, null) as ShizukuRemoteProcess
        try {
            val out = ByteArrayOutputStream()
            val err = ByteArrayOutputStream()
            val readers = listOf(drain(process.inputStream, out), drain(process.errorStream, err))
            process.outputStream.use { sink -> stdin?.inputStream()?.use { it.copyTo(sink) } }
            val done = process.waitForTimeout(if (stdin != null) INSTALL_TIMEOUT_MS else COMMAND_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            readers.forEach { it.join(1_000) }
            val text = synchronized(out) { out.toString(Charsets.UTF_8.name()) } + synchronized(err) { err.toString(Charsets.UTF_8.name()) }
            if (done) text else "timed out $text"
        } finally {
            runCatching { process.destroy() }
        }
    }.getOrElse { e -> "failed: ${e.cause ?: e}" }

    private fun drain(input: InputStream, into: ByteArrayOutputStream) = Thread {
        runCatching {
            val buf = ByteArray(8_192)
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                synchronized(into) { if (into.size() < MAX_OUTPUT) into.write(buf, 0, minOf(n, MAX_OUTPUT - into.size())) }
            }
        }
    }.also { it.isDaemon = true; it.start() }
}
