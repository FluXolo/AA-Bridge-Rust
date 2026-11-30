package dev.caraalink.aa

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import dev.caraalink.diagnostics.DiagnosticLogger
import dev.caraalink.settings.AppSettings
import rikka.shizuku.Shizuku
import java.util.concurrent.TimeUnit

/**
 * Starts Android Auto's developer head unit server when the car connects and
 * stops it again after the phone is unplugged, so the driver doesn't have to
 * tap "Start head unit server" in Android Auto's developer menu every drive.
 *
 * Opt-in (Settings, off by default). It uses Shizuku only when Android Auto's
 * service can't be started directly.
 *
 * Shizuku runs commands with shell (or root) rights, so this file is the only
 * place that touches it, and it is kept deliberately narrow:
 * - The only commands are `am start-foreground-service`, `am startservice`,
 *   `am stopservice` and `am force-stop`, run as a fixed argument list.
 *   Shizuku runs that with exec, not through a shell, so nothing in an argument
 *   is ever interpreted.
 * - The only target is Android Auto's package and its head unit service. The
 *   service class name is read from Android Auto's own manifest and must match
 *   [CLASS_NAME] and that package, or nothing runs.
 * - Nothing outside this app can trigger it: no exported component calls it,
 *   and it runs only from CarSession when a car is connected.
 * - It needs the driver to switch it on here and grant Shizuku's own permission
 *   prompt. Without both, it does nothing.
 */
object HeadUnitAutoStart {
    private const val AA_PACKAGE = "com.google.android.projection.gearhead"
    private const val SERVICE_SIMPLE_NAME = "DeveloperHeadUnitNetworkService"
    private const val KNOWN_SERVICE = "$AA_PACKAGE.companion.$SERVICE_SIMPLE_NAME"
    /** A plain Java class name: dotted identifiers, nothing a command line could read as anything else. */
    private val CLASS_NAME = Regex("^[A-Za-z_][A-Za-z0-9_]*(\\.[A-Za-z_][A-Za-z0-9_$]*)+$")
    private const val AM = "/system/bin/am"
    const val PERMISSION_REQUEST_CODE = 6767
    private const val COMMAND_TIMEOUT_MS = 8_000L
    private const val LISTEN_WAIT_MS = 6_000L
    /** Unplug-and-replug (or a dropped link that reconnects) within this keeps the server up. */
    private const val STOP_DELAY_MS = 10_000L

    enum class Status { OFF, NO_ANDROID_AUTO, SHIZUKU_NOT_RUNNING, SHIZUKU_TOO_OLD, NEEDS_PERMISSION, READY }

    private val main by lazy { Handler(Looper.getMainLooper()) }
    @Volatile private var startedByUs = false
    @Volatile private var pendingStop: Runnable? = null

    fun enabled(context: Context) = AppSettings.shizukuAutoStart(context)

    /** What the Settings row shows. */
    fun status(context: Context): Status = when {
        !enabled(context) -> Status.OFF
        component(context) == null -> Status.NO_ANDROID_AUTO
        exported(context) -> Status.READY // started directly; Shizuku not needed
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
     * the setting is on and it isn't running. Returns true once it is listening.
     */
    fun start(context: Context): Boolean {
        cancelStop()
        if (!enabled(context)) return false
        if (AndroidAutoServer.isRunning()) return true
        val log = DiagnosticLogger(context, "hu-autostart")
        val service = component(context) ?: run {
            log.log("Android Auto's head unit service not found -- not starting")
            return false
        }
        if (exported(context)) {
            log.log("starting ${service.flattenToShortString()} directly")
            val started = runCatching { context.startService(Intent().setComponent(service)) }
                .onFailure { log.log("direct start failed: $it") }.isSuccess
            if (started && waitForServer()) return true.also { startedByUs = true }
        }
        if (!shizukuReady()) {
            log.log("Shizuku not ready (${status(context)}) -- leaving the server to the driver")
            return false
        }
        // Plain start first: a foreground start makes Android crash Android Auto
        // if its service doesn't promote itself in time, so that's only the fallback
        // (newer Android refuses plain starts of a backgrounded app's service).
        for (verb in listOf("startservice", "start-foreground-service")) {
            val result = am(log, verb, "-n", service.flattenToString())
            log.log("am $verb -> $result")
            if (waitForServer()) {
                startedByUs = true
                log.log("head unit server listening")
                return true
            }
        }
        log.log("head unit server still not listening after Shizuku start")
        return false
    }

    /** After a USB car session ends: stop the server we started, unless the car comes back within [STOP_DELAY_MS]. */
    fun scheduleStop(context: Context) {
        if (!startedByUs) return
        val app = context.applicationContext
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

    private fun stopNow(context: Context) {
        if (!startedByUs) return
        val log = DiagnosticLogger(context, "hu-autostart")
        val service = component(context) ?: return
        startedByUs = false
        if (exported(context)) {
            runCatching { context.stopService(Intent().setComponent(service)) }.onFailure { log.log("direct stop failed: $it") }
        } else if (shizukuReady()) {
            log.log("am stopservice -> ${am(log, "stopservice", "-n", service.flattenToString())}")
        }
        Thread.sleep(3_000)
        // Android Auto doesn't always let go of the port on stopservice; close it for real.
        if (AndroidAutoServer.isRunning() && shizukuReady()) {
            log.log("server still listening -- am force-stop $AA_PACKAGE -> ${am(log, "force-stop", AA_PACKAGE)}")
        }
        log.log("head unit server stopped: ${!AndroidAutoServer.isRunning()}")
    }

    private fun waitForServer(): Boolean {
        val until = System.currentTimeMillis() + LISTEN_WAIT_MS
        while (System.currentTimeMillis() < until) {
            if (AndroidAutoServer.isRunning()) return true
            Thread.sleep(300)
        }
        return AndroidAutoServer.isRunning()
    }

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

    private fun exported(context: Context): Boolean {
        val service = component(context) ?: return false
        return runCatching {
            @Suppress("DEPRECATION")
            context.packageManager.getServiceInfo(service, PackageManager.MATCH_DISABLED_COMPONENTS).let { it.exported && it.permission == null }
        }.getOrDefault(false)
    }

    private fun shizukuAlive() = runCatching { Shizuku.pingBinder() }.getOrDefault(false)

    private fun shizukuGranted() = runCatching { Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED }.getOrDefault(false)

    /** Running, new enough, permission granted, and really shell (2000) or root (0). */
    private fun shizukuReady(): Boolean = shizukuAlive() && !Shizuku.isPreV11() && shizukuGranted() &&
        runCatching { Shizuku.getUid() }.getOrNull().let { it == 0 || it == 2000 }

    /**
     * Runs `/system/bin/am` with [args] through Shizuku. Only [AM] is ever run,
     * with a fixed verb and the checked component or package. Returns the exit
     * code and the first bit of output, or the error.
     */
    private fun am(log: DiagnosticLogger, vararg args: String): String {
        require(args.isNotEmpty() && args[0] in ALLOWED_VERBS) { "am verb not allowed" }
        return runCatching {
            // Shizuku 13 keeps newProcess private (it nudges apps towards its
            // UserService). It still works and is the smallest surface for a
            // single fixed command, so it's called by reflection.
            val newProcess = Shizuku::class.java.getDeclaredMethod(
                "newProcess", Array<String>::class.java, Array<String>::class.java, String::class.java,
            ).apply { isAccessible = true }
            val process = newProcess.invoke(null, arrayOf(AM, *args), null, null) as Process
            try {
                if (!process.waitFor(COMMAND_TIMEOUT_MS, TimeUnit.MILLISECONDS)) return@runCatching "timed out"
                val out = (process.inputStream.readUpTo(512) + process.errorStream.readUpTo(512)).decodeToString().trim()
                "exit=${process.exitValue()} ${out.take(200)}"
            } finally {
                process.destroy()
            }
        }.getOrElse { e -> "failed: ${e.cause ?: e}".also { log.log("Shizuku am error: $it") } }
    }

    private val ALLOWED_VERBS = setOf("start-foreground-service", "startservice", "stopservice", "force-stop")

    private fun java.io.InputStream.readUpTo(max: Int): ByteArray {
        val buf = ByteArray(max)
        var n = 0
        while (n < max) {
            if (available() <= 0) break
            val r = read(buf, n, max - n)
            if (r <= 0) break
            n += r
        }
        return buf.copyOf(n)
    }
}
