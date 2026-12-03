package dev.caraalink.update

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.os.Build
import dev.caraalink.aa.HeadUnitAutoStart
import dev.caraalink.diagnostics.DiagnosticLogger
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

/**
 * In-app updates from this fork's GitHub releases.
 *
 * Checks the latest release, downloads its APK, verifies it, then installs it:
 * silently through Shizuku when that's set up, otherwise through Android's own
 * "Update this app?" prompt.
 *
 * An installer is a powerful thing, so the APK must pass every check here
 * before anything installs it:
 * - It comes over HTTPS from this repo's release downloads, and only from
 *   GitHub's hosts, even after redirects.
 * - It's at most [MAX_APK_BYTES].
 * - Its package name is this app's, its version code is higher than the
 *   installed one, and it's signed with exactly the installed app's
 *   certificate(s).
 * Android enforces the same-signer rule again on install, for both paths.
 */
object Updater {
    private const val REPO = "Trabiz0/AA-Bridge"
    private const val LATEST = "https://api.github.com/repos/$REPO/releases/latest"
    private const val DOWNLOAD_PREFIX = "https://github.com/$REPO/releases/download/"
    private val GITHUB_HOSTS = setOf("github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com")
    private const val MAX_APK_BYTES = 150L * 1024 * 1024

    data class Release(val tag: String, val apkUrl: String)

    /** Latest release on GitHub. Throws on network or format problems. */
    fun latest(): Release {
        val conn = open(LATEST)
        val json = try {
            if (conn.responseCode != 200) error("GitHub answered ${conn.responseCode}")
            JSONObject(conn.inputStream.use { it.readUpTo(256 * 1024).decodeToString() })
        } finally {
            conn.disconnect()
        }
        val tag = json.getString("tag_name")
        require(TAG.matches(tag)) { "unexpected tag $tag" }
        val assets = json.getJSONArray("assets")
        val apk = (0 until assets.length()).map { assets.getJSONObject(it) }
            .map { it.optString("browser_download_url") }
            .firstOrNull { it.endsWith(".apk") && it.startsWith("$DOWNLOAD_PREFIX$tag/") }
            ?: error("release $tag has no APK")
        return Release(tag, apk)
    }

    private val TAG = Regex("^v?\\d{1,4}(\\.\\d{1,4}){0,3}$")

    /** "v1.7.02" newer than "1.7.01"? Compares the numbers one by one, so 1.10 > 1.9 and 1.7.02 > 1.7.01. */
    fun isNewer(tag: String, current: String): Boolean {
        val a = numbers(tag)
        val b = numbers(current)
        for (i in 0 until maxOf(a.size, b.size)) {
            val x = a.getOrElse(i) { 0 }
            val y = b.getOrElse(i) { 0 }
            if (x != y) return x > y
        }
        return false
    }

    private fun numbers(v: String) = Regex("\\d+").findAll(v).map { it.value.take(6).toInt() }.toList()

    /** Downloads [release]'s APK into the app's private cache, reporting 0..100. */
    fun download(context: Context, release: Release, progress: (Int) -> Unit): File {
        require(release.apkUrl.startsWith(DOWNLOAD_PREFIX)) { "not this repo's release" }
        val dir = File(context.cacheDir, "updates").apply { deleteRecursively(); mkdirs() }
        val file = File(dir, "update.apk")
        val conn = open(release.apkUrl)
        try {
            if (conn.responseCode != 200) error("download answered ${conn.responseCode}")
            // Redirects (to GitHub's file hosts) must stay on HTTPS and on GitHub.
            require(conn.url.protocol == "https" && conn.url.host in GITHUB_HOSTS) { "redirected off GitHub: ${conn.url.host}" }
            val total = conn.contentLengthLong
            require(total <= MAX_APK_BYTES) { "APK too large" }
            conn.inputStream.use { input ->
                file.outputStream().use { out ->
                    val buf = ByteArray(64 * 1024)
                    var done = 0L
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        done += n
                        require(done <= MAX_APK_BYTES) { "APK too large" }
                        out.write(buf, 0, n)
                        if (total > 0) progress((done * 100 / total).toInt())
                    }
                }
            }
        } finally {
            conn.disconnect()
        }
        return file
    }

    /** Null when [apk] is a newer build of this app signed with the same key; otherwise why not. */
    fun verify(context: Context, apk: File): String? {
        val pm = context.packageManager
        val flags = PackageManager.GET_SIGNING_CERTIFICATES
        val archive = pm.getPackageArchiveInfo(apk.path, flags) ?: return "not a valid APK"
        if (archive.packageName != context.packageName) return "wrong app (${archive.packageName})"
        val installed = pm.getPackageInfo(context.packageName, flags)
        if (archive.longVersionCode <= installed.longVersionCode) return "not newer than the installed version"
        val theirs = archive.signingInfo?.apkContentsSigners?.map { it.toCharsString() }?.toSet()
        val ours = installed.signingInfo?.apkContentsSigners?.map { it.toCharsString() }?.toSet()
        if (theirs.isNullOrEmpty() || ours.isNullOrEmpty() || theirs != ours) return "signed with a different key"
        return null
    }

    /**
     * Installs a verified [apk]. Through Shizuku it's silent (and this app
     * restarts straight away). Otherwise Android shows its update prompt.
     */
    fun install(context: Context, apk: File, log: DiagnosticLogger): String {
        verify(context, apk)?.let { return "refused: $it" }
        if (HeadUnitAutoStart.shizukuInstallReady()) {
            log.log("installing through Shizuku")
            val result = HeadUnitAutoStart.installApk(apk).trim()
            if (result.contains("Success")) return "installed"
            log.log("Shizuku install didn't work, asking Android instead: $result")
        }
        log.log("installing through Android's installer")
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED)
        }
        val id = installer.createSession(params)
        installer.openSession(id).use { session ->
            session.openWrite("base.apk", 0, apk.length()).use { out ->
                apk.inputStream().use { it.copyTo(out) }
                session.fsync(out)
            }
            // Explicit intent to our own unexported receiver. Mutable only so the
            // installer can add its status extras.
            val intent = Intent(context, InstallResultReceiver::class.java)
            val pi = PendingIntent.getBroadcast(
                context, id, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
            )
            session.commit(pi.intentSender)
        }
        return "waiting for you to confirm"
    }

    private fun open(url: String): HttpURLConnection {
        val u = URL(url)
        require(u.protocol == "https") { "not https" }
        return (u.openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 30_000
            instanceFollowRedirects = true
            setRequestProperty("Accept", "application/vnd.github+json, application/octet-stream")
            setRequestProperty("User-Agent", "AA-Bridge-updater")
        }
    }

    private fun java.io.InputStream.readUpTo(max: Int): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val buf = ByteArray(8_192)
        while (out.size() < max) {
            val n = read(buf, 0, minOf(buf.size, max - out.size()))
            if (n < 0) break
            out.write(buf, 0, n)
        }
        return out.toByteArray()
    }
}

/** Android's installer reports here; when it needs the user's OK, show its confirmation screen. */
class InstallResultReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        val log = DiagnosticLogger(context, "updater")
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            @Suppress("DEPRECATION")
            val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
            log.log("asking the user to confirm the update")
            runCatching { context.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                .onFailure { log.log("couldn't show the confirmation: $it") }
        } else {
            log.log("install status=$status ${intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)}")
        }
    }
}
