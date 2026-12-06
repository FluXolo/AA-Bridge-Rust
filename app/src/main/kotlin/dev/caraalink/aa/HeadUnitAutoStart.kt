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
import dev.caraalink.diagnostics.DiagnosticLogger
import dev.caraalink.settings.AppSettings
import rikka.shizuku.Shizuku
import rikka.shizuku.ShizukuRemoteProcess
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.util.concurrent.TimeUnit

/**
 * Starts Android Auto's developer head unit server when the car connects and
 * stops it again after the phone is unplugged, so the driver doesn't have to
 * open Android Auto's settings and tap ⋮ > "Start head unit server" every drive.
 *
 * Opt-in (Settings, off by default) and needs Shizuku.
 *
 * Why it taps instead of calling the service directly: Android Auto's head unit
 * service isn't exported, so Android only lets Android Auto itself, the system
 * or root start it. Shizuku normally runs as the shell user (2000), which gets
 * "not exported" for that (this is what Release 5 hit). The shell user *can* read
 * the screen and inject taps, so this does exactly what the driver does by hand:
 * opens Android Auto's settings, opens ⋮, taps "Start head unit server", and
 * goes back. With Shizuku in root mode, the direct service start is tried first.
 * Stopping uses `am force-stop`, which the shell user is allowed to do.
 *
 * Shizuku gives shell rights, so everything that uses it is in this file and
 * kept narrow:
 * - Commands come only from [Cmd]: fixed binaries and arguments, with tap
 *   coordinates and the install size as checked integers. The one install
 *   command (`pm install` from stdin) only ever gets an APK that Updater has
 *   verified as a newer build of this app, signed with this app's key. Shizuku runs them with exec, not a shell,
 *   so no argument is ever interpreted.
 * - Taps only land on nodes that belong to Android Auto (see HeadUnitUi), and
 *   only while Android Auto is the app in front.
 * - The only targets are Android Auto's package and its own settings screen.
 * - Nothing outside this app can trigger it, and car data never reaches it.
 *   It runs only from CarSession while a car is connected, and only once the
 *   driver has switched it on and granted Shizuku's prompt.
 */
object HeadUnitAutoStart {
    private const val AA_PACKAGE = HeadUnitUi.AA_PACKAGE
    private const val SERVICE_SIMPLE_NAME = "DeveloperHeadUnitNetworkService"
    /** A plain Java class name: dotted identifiers, nothing a command line could read as anything else. */
    private val CLASS_NAME = Regex("^[A-Za-z_][A-Za-z0-9_]*(\\.[A-Za-z_][A-Za-z0-9_$]*)+$")
    const val PERMISSION_REQUEST_CODE = 6767
    private const val COMMAND_TIMEOUT_MS = 10_000L
    private const val LISTEN_WAIT_MS = 6_000L
    /** Unplug-and-replug (or a dropped link that reconnects) within this keeps the server up. */
    private const val STOP_DELAY_MS = 5_000L
    private const val MAX_OUTPUT = 1_000_000
    /** How long to wait for Shizuku's binder after a cold start. */
    private const val SHIZUKU_WAIT_MS = 10_000L
    private const val INSTALL_TIMEOUT_MS = 180_000L
    /** Times Android Auto's settings are reopened when they close mid-way. */
    private const val MAX_REOPENS = 2

    enum class Status { OFF, NO_ANDROID_AUTO, SHIZUKU_NOT_RUNNING, SHIZUKU_TOO_OLD, NEEDS_PERMISSION, READY }

    private val main by lazy { Handler(Looper.getMainLooper()) }
    /** Car sessions alive right now. The server is only stopped when there are none. */
    private val sessions = java.util.Collections.synchronizedSet(HashSet<Any>())
    @Volatile private var pendingStop: Runnable? = null
    @Volatile private var unlockReceiver: BroadcastReceiver? = null
    private val running = Any()

    fun enabled(context: Context) = AppSettings.shizukuAutoStart(context)

    /** What the Settings row shows. */
    fun status(context: Context): Status = when {
        !enabled(context) -> Status.OFF
        !aaInstalled(context) -> Status.NO_ANDROID_AUTO
        !shizukuAlive() -> Status.SHIZUKU_NOT_RUNNING
        Shizuku.isPreV11() -> Status.SHIZUKU_TOO_OLD
        !shizukuGranted() -> Status.NEEDS_PERMISSION
        else -> Status.READY
    }

    /** Shows Shizuku's own permission prompt; the answer arrives through Shizuku's result listener. */
    fun requestPermission(): Boolean {
        if (!shizukuAlive() || Shizuku.isPreV11() || shizukuGranted()) return false
        return runCatching { Shizuku.requestPermission(PERMISSION_REQUEST_CODE) }.isSuccess
    }

    /**
     * Blocking, so call it off the main thread. Starts the head unit server if
     * the setting is on and it isn't running. Returns true once it's listening.
     * If the phone is locked, it waits for the driver to unlock it and then
     * starts it; CarSession's server poll picks it up from there.
     */
    fun start(context: Context): Boolean {
        cancelStop()
        if (!enabled(context)) return false
        if (AndroidAutoServer.isRunning()) return true
        val app = context.applicationContext
        val log = DiagnosticLogger(app, "hu-autostart")
        // Plugging in cold-starts this app, and Shizuku only hands over its
        // binder a moment later (a real log: 1.8 s after the first check). Give
        // it time instead of giving up straight away.
        if (!shizukuAlive()) {
            log.log("waiting for Shizuku's binder")
            val until = System.currentTimeMillis() + SHIZUKU_WAIT_MS
            while (!shizukuAlive() && System.currentTimeMillis() < until) Thread.sleep(200)
        }
        if (!shizukuReady()) {
            log.log("Shizuku not ready (${status(app)}) -- leaving the server to the driver")
            return false
        }
        log.log("Shizuku uid=${runCatching { Shizuku.getUid() }.getOrNull()}")
        if (startService(app, log)) return true
        if (locked(app)) {
            log.log("phone locked -- will tap Start head unit server once it's unlocked")
            main.post { startAfterUnlock(app) }
            return false
        }
        return startByTapping(app, log)
    }

    /** Root Shizuku only: start the (unexported) service directly. Shell gets "not exported", so skip it there. */
    private fun startService(context: Context, log: DiagnosticLogger): Boolean {
        if (runCatching { Shizuku.getUid() }.getOrNull() != 0) return false
        val service = component(context) ?: return false
        for (verb in listOf(Cmd.Verb.STARTSERVICE, Cmd.Verb.START_FOREGROUND_SERVICE)) {
            log.log("am $verb -> ${run(Cmd.serviceCommand(verb, service))}")
            if (waitForServer()) return true.also { log.log("server listening (service start)") }
        }
        return false
    }

    /** Does what the driver does: Android Auto settings > ⋮ > Start head unit server, then back. */
    private fun startByTapping(context: Context, log: DiagnosticLogger): Boolean = synchronized(running) {
        if (AndroidAutoServer.isRunning()) true else tapStart(context, log)
    }

    private fun tapStart(context: Context, log: DiagnosticLogger): Boolean {
        val power = context.getSystemService(PowerManager::class.java)
        if (power?.isInteractive == false) log.log("wake -> ${run(Cmd.key(Cmd.Key.WAKEUP))}")
        // A swipe-only lock screen would sit on top of Android Auto's settings; a PIN/pattern one waits for unlock (start()).
        log.log("dismiss keyguard -> ${run(Cmd.dismissKeyguard())}")
        log.log("open AA settings -> ${run(Cmd.openAaSettings()).take(200)}")
        var tapped = false
        var menuOpened = false
        var reopens = 0
        var aaShowing = false
        try {
            for (attempt in 1..10) {
                // A screen dump already waits for the UI to settle, so only a short pause first.
                Thread.sleep(if (attempt == 1) 700 else 400)
                val dump = dumpScreen()
                val nodes = HeadUnitUi.parse(dump)
                aaShowing = HeadUnitUi.aaInFront(nodes)
                if (!aaShowing) {
                    val why = if (nodes.isEmpty()) dump.take(300) else nodes.map { it.pkg }.distinct().toString()
                    log.log("attempt $attempt: Android Auto not in front (${nodes.size} nodes): $why")
                    // A real drive (1.7.04): right after a force-stop, the menu tap left Android
                    // Auto's settings and the phone went home. Open them again and start over.
                    if (nodes.isNotEmpty() && reopens < MAX_REOPENS) {
                        reopens++
                        menuOpened = false
                        log.log("reopen AA settings ($reopens/$MAX_REOPENS) -> ${run(Cmd.openAaSettings()).take(200)}")
                        Thread.sleep(1_500)
                    }
                    continue
                }
                if (HeadUnitUi.stopItem(nodes) != null) {
                    log.log("menu says Stop head unit server -- already running")
                    break
                }
                val start = HeadUnitUi.startItem(nodes)
                if (start != null) {
                    log.log("tap Start head unit server at ${start.where} -> ${run(Cmd.tap(start.centerX, start.centerY))}")
                    tapped = true
                    break
                }
                val overflow = HeadUnitUi.overflowButton(nodes, guessByPosition = !menuOpened)
                if (overflow != null) {
                    log.log("attempt $attempt: open menu at ${overflow.where} -> ${run(Cmd.tap(overflow.centerX, overflow.centerY))}")
                    menuOpened = true
                } else if (!menuOpened) {
                    log.log("attempt $attempt: no menu button found -- trying the menu key -> ${run(Cmd.key(Cmd.Key.MENU))}")
                    menuOpened = true
                } else {
                    // Never guess inside an open menu: it also holds "Quit developer mode".
                    val labels = HeadUnitUi.onlyAa(nodes).map { it.label }.filter { it.isNotEmpty() }.take(15)
                    log.log("attempt $attempt: no Start head unit server on screen: $labels")
                }
            }
            val up = tapped && waitForServer()
            log.log("tap start ${if (up) "worked" else "did not start the server"} (tapped=$tapped)")
            return up || AndroidAutoServer.isRunning()
        } finally {
            // Leave Android Auto's settings screen so the phone goes back to what it was
            // showing. In the background, so the car doesn't wait on it: reading the screen
            // again first cost about 9 s on a real drive (1.7.04).
            if (aaShowing) {
                Thread({
                    Thread.sleep(300)
                    log.log("back -> ${run(Cmd.key(Cmd.Key.BACK))}")
                }, "hu-autostart-back").start()
            }
        }
    }

    /** Main thread. */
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
        // ACTION_USER_PRESENT is a protected system broadcast, so no other app can send it.
        androidx.core.content.ContextCompat.registerReceiver(
            app, receiver, IntentFilter(Intent.ACTION_USER_PRESENT), androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED,
        )
    }

    /** Main thread. */
    private fun clearUnlockWait(app: Context) {
        val r = unlockReceiver ?: return
        unlockReceiver = null
        runCatching { app.unregisterReceiver(r) }
    }

    /** A car session opened: keep the server up, even if an older session is still closing. */
    fun carConnected(session: Any) {
        sessions += session
        cancelStop()
    }

    /**
     * A car session ended. With the setting on and [stopServer], stops the head
     * unit server (whoever started it) unless a car is back within [STOP_DELAY_MS].
     */
    fun carGone(context: Context, session: Any, stopServer: Boolean) {
        val wasOpen = sessions.remove(session)
        val app = context.applicationContext
        if (sessions.isEmpty()) main.post { clearUnlockWait(app) }
        if (!wasOpen || !stopServer || !enabled(app) || sessions.isNotEmpty()) return
        // The foreground service is going away too; keep the CPU up for the few seconds this takes.
        runCatching {
            app.getSystemService(PowerManager::class.java)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "aabridge:hu-autostop").acquire(STOP_DELAY_MS + 10_000L)
        }
        val stop = Runnable {
            pendingStop = null
            Thread({ stopNow(app) }, "hu-autostop").start()
        }
        cancelStop()
        pendingStop = stop
        main.postDelayed(stop, STOP_DELAY_MS)
    }

    private fun cancelStop() {
        pendingStop?.let(main::removeCallbacks)
        pendingStop = null
    }

    private fun stopNow(context: Context) = synchronized(running) {
        val log = DiagnosticLogger(context, "hu-autostart")
        when {
            sessions.isNotEmpty() -> log.log("car is back -- leaving the head unit server on")
            !AndroidAutoServer.isRunning() -> log.log("head unit server already off")
            !shizukuReady() -> log.log("Shizuku gone -- can't stop the head unit server")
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

    private fun locked(context: Context) =
        context.getSystemService(KeyguardManager::class.java)?.isDeviceLocked == true

    private fun aaInstalled(context: Context) =
        runCatching { context.packageManager.getPackageInfo(AA_PACKAGE, 0) }.isSuccess

    /** Android Auto's head unit service, read from its manifest and checked; null when it's missing or looks wrong. */
    private fun component(context: Context): ComponentName? {
        val name = runCatching {
            @Suppress("DEPRECATION")
            context.packageManager.getPackageInfo(AA_PACKAGE, PackageManager.GET_SERVICES or PackageManager.MATCH_DISABLED_COMPONENTS)
                .services?.map { it.name }?.firstOrNull { it.substringAfterLast('.') == SERVICE_SIMPLE_NAME }
        }.getOrNull() ?: return null
        if (!isSafeServiceName(name)) return null
        return ComponentName(AA_PACKAGE, name)
    }

    /** Only a plain class name inside Android Auto's own package. */
    internal fun isSafeServiceName(name: String): Boolean =
        name.length <= 200 && CLASS_NAME.matches(name) && name.startsWith("$AA_PACKAGE.") &&
            name.substringAfterLast('.') == SERVICE_SIMPLE_NAME

    private fun shizukuAlive() = runCatching { Shizuku.pingBinder() }.getOrDefault(false)

    private fun shizukuGranted() = runCatching { Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED }.getOrDefault(false)

    /** Running, new enough, permission granted, and really shell (2000) or root (0). */
    private fun shizukuReady(): Boolean = shizukuAlive() && !Shizuku.isPreV11() && shizukuGranted() &&
        runCatching { Shizuku.getUid() }.getOrNull().let { it == 0 || it == 2000 }

    /**
     * Every command this app can run through Shizuku. The constructor is
     * private, so nothing outside these builders can make one.
     */
    class Cmd private constructor(val argv: List<String>) {
        enum class Verb(val arg: String) {
            STARTSERVICE("startservice"), START_FOREGROUND_SERVICE("start-foreground-service");
            override fun toString() = arg
        }
        enum class Key(val code: String) { WAKEUP("224"), MENU("82"), BACK("4") }

        companion object {
            private const val AM = "/system/bin/am"
            private const val INPUT = "/system/bin/input"
            private const val UIAUTOMATOR = "/system/bin/uiautomator"
            /** The phone's own screen; without it a key can go to the car's virtual display. */
            private const val PHONE_DISPLAY = "0"
            private const val CAT = "/system/bin/cat"
            private const val PM = "/system/bin/pm"
            private const val WM = "/system/bin/wm"
            private const val RM = "/system/bin/rm"
            /** Shell-owned scratch file for the screen dump; read and deleted straight away. */
            private const val DUMP_FILE = "/data/local/tmp/aabridge-ui.xml"

            fun serviceCommand(verb: Verb, service: ComponentName): Cmd {
                require(service.packageName == AA_PACKAGE && isSafeServiceName(service.className))
                return Cmd(listOf(AM, verb.arg, "-n", service.flattenToString()))
            }
            /** Android Auto's exported settings screen, through its own settings deep link. */
            fun openAaSettings() = Cmd(listOf(AM, "start", "-a", "$AA_PACKAGE.SETTINGS", "-p", AA_PACKAGE))
            fun dismissKeyguard() = Cmd(listOf(WM, "dismiss-keyguard"))
            fun forceStopAa() = Cmd(listOf(AM, "force-stop", AA_PACKAGE))
            fun key(key: Key) = Cmd(listOf(INPUT, "-d", PHONE_DISPLAY, "keyevent", key.code))
            fun tap(x: Int, y: Int): Cmd {
                require(HeadUnitUi.validPoint(x, y))
                return Cmd(listOf(INPUT, "-d", PHONE_DISPLAY, "tap", x.toString(), y.toString()))
            }
            /** `pm install -r -S <size>` reads the APK from stdin. */
            fun installFromStdin(size: Long): Cmd {
                require(size in 1..(200L * 1024 * 1024))
                return Cmd(listOf(PM, "install", "-r", "-S", size.toString()))
            }
            fun dumpUi() = Cmd(listOf(UIAUTOMATOR, "dump", DUMP_FILE))
            fun readDump() = Cmd(listOf(CAT, DUMP_FILE))
            fun deleteDump() = Cmd(listOf(RM, "-f", DUMP_FILE))
        }
    }

    /** Shizuku can install updates (Updater): running, new enough and permitted. Doesn't need the auto-start switch. */
    fun shizukuInstallReady() = shizukuReady()

    /**
     * Installs an APK that Updater has already verified, by streaming it into
     * `pm install` (like `adb install`). No file is shared with the shell user.
     * Android still refuses an update signed with a different key.
     */
    fun installApk(apk: java.io.File): String {
        if (!shizukuReady()) return "Shizuku not ready"
        return run(Cmd.installFromStdin(apk.length()), apk)
    }

    /** The screen's view tree as XML (empty on failure). The dump file is deleted right after reading. */
    private fun dumpScreen(): String = try {
        run(Cmd.dumpUi())
        run(Cmd.readDump())
    } finally {
        run(Cmd.deleteDump())
    }

    /** Runs [cmd] through Shizuku and returns its output (or the error), reading while it runs so a big UI dump can't stall. */
    private fun run(cmd: Cmd, stdin: java.io.File? = null): String = runCatching {
        // Shizuku 13 keeps newProcess private (it nudges apps towards its
        // UserService). It still works and is the smallest surface for fixed
        // commands, so it's called by reflection.
        val newProcess = Shizuku::class.java.getDeclaredMethod(
            "newProcess", Array<String>::class.java, Array<String>::class.java, String::class.java,
        ).apply { isAccessible = true }
        val process = newProcess.invoke(null, cmd.argv.toTypedArray(), null, null) as ShizukuRemoteProcess
        try {
            val out = ByteArrayOutputStream()
            val err = ByteArrayOutputStream()
            val readers = listOf(drain(process.inputStream, out), drain(process.errorStream, err))
            process.outputStream.use { sink -> stdin?.inputStream()?.use { it.copyTo(sink) } }
            // Not Process.waitFor(timeout): it polls exitValue() and expects
            // IllegalThreadStateException, but over Shizuku's binder that arrives as
            // IllegalArgumentException ("process hasn't exited"), so every command
            // up to 1.7.02 was destroyed as soon as it started.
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
