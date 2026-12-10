package dev.caraalink.diagnostics

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import dev.caraalink.nativebridge.NativeBridge
import java.io.File

/**
 * Writes timestamped lines to the single app-wide rotating log file managed by
 * Rust (`bridge-core::diagnostics::DiagnosticLogger`). Android APIs are used
 * only to resolve app storage paths, build [FileProvider] share intents, and
 * copy exports to MediaStore Downloads.
 */
class DiagnosticLogger(private val context: Context, private val tag: String) {

    private val logsPath: String
        get() = logDir(context).absolutePath

    fun log(line: String) = NativeBridge.diagLog(logsPath, tag, line)

    /** Logs [bytes] as a classic hex+ASCII dump, [direction] e.g. "RX"/"TX". */
    fun logBytes(direction: String, bytes: ByteArray, length: Int) =
        NativeBridge.diagLogBytes(logsPath, tag, direction, bytes, length)

    fun latestLogFile(): File {
        val path = NativeBridge.diagLatestLogFile(logsPath)
        return if (path != null) File(path) else File(logDir(context), "caraalink.log")
    }

    /** Builds a share-sheet [Intent] for the current log file. */
    fun shareLatestIntent(): Intent = shareFileIntent(latestLogFile())

    fun shareFileIntent(file: File): Intent {
        val uri: Uri = FileProvider.getUriForFile(
            context,
            "${context.packageName}.fileprovider",
            file,
        )
        return Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
    }

    /** Zips every log file in Rust and builds a share-sheet [Intent]. */
    fun shareAllLogsIntent(): Intent {
        val reportsDir = File(context.cacheDir, "reports").apply { mkdirs() }
        val zipPath = NativeBridge.diagZipAllLogs(logsPath, reportsDir.absolutePath)
            ?: return shareLatestIntent()
        val zip = File(zipPath)
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", zip)
        return Intent(Intent.ACTION_SEND).apply {
            type = "application/zip"
            putExtra(Intent.EXTRA_STREAM, uri)
            putExtra(Intent.EXTRA_SUBJECT, zip.name)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
    }

    /** Copies [file] into public Downloads via MediaStore (API 29+ scoped storage). */
    fun saveToDownloads(file: File): String? {
        val name = "AABridge-${file.name}"
        val resolver = context.contentResolver
        val values = android.content.ContentValues().apply {
            put(android.provider.MediaStore.Downloads.DISPLAY_NAME, name)
            put(android.provider.MediaStore.Downloads.MIME_TYPE, "text/plain")
        }
        val uri = resolver.insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: return null
        return runCatching {
            resolver.openOutputStream(uri)?.use { out -> file.inputStream().use { it.copyTo(out) } }
            name
        }.getOrNull()
    }

    companion object {
        private fun logDir(context: Context): File =
            File(context.getExternalFilesDir(null), "logs").apply { mkdirs() }

        /** Deletes every rolled-over log file and starts fresh on the next write. */
        fun clearAll(context: Context) {
            NativeBridge.diagClearAll(logDir(context).absolutePath)
        }
    }
}
