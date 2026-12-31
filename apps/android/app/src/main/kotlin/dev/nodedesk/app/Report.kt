package dev.nodedesk.app

import android.content.ClipData
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.widget.Toast
import androidx.core.content.FileProvider
import java.io.File
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The last lines are the ones that matter. */
private const val MOST_LINES = 5000

/** So many seconds Android may need to give the lines. */
private const val PATIENCE = 10L

/**
 * What stands in the report. The lines never hold names, addresses or anything that somebody typed, see log.rs. Android
 * puts a line about its own buffer in between, which nobody needs.
 */
fun report(version: String, phone: String, android: String, lines: List<String>) =
    (listOf("NodeDesk $version, $phone, Android $android", "") + lines.filterNot { it.startsWith("-----") }.takeLast(MOST_LINES)).joinToString("\n", postfix = "\n")

/** Android keeps what an app has said for a while, and the app may read its own lines. */
private fun lines(place: File): List<String> {
    // In a file, because a pipe that nobody reads would hold it up.
    val reading = ProcessBuilder("logcat", "-d", "-v", "time", "-s", "NodeDesk").redirectErrorStream(true).redirectOutput(place).start()
    check(reading.waitFor(PATIENCE, TimeUnit.SECONDS)) { reading.destroy() }
    return place.readLines()
}

/** Opens the page of Android for sending the report. */
suspend fun sendReport(context: Context, version: String) {
    val send = withContext(Dispatchers.IO) {
        runCatching {
            // Only the newest one is kept, always in the same place.
            val folder = File(context.cacheDir, "report").apply { mkdirs() }
            val file = File(folder, "NodeDesk-report.txt")
            file.writeText(report(version, "${Build.MANUFACTURER} ${Build.MODEL}", Build.VERSION.RELEASE, lines(file)))
            val address = FileProvider.getUriForFile(context, "${context.packageName}.copied", file)
            Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_STREAM, address)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).apply { clipData = ClipData.newRawUri(null, address) }
        }.getOrNull()
    }
    // NodeDesk takes no files from itself.
    val mine = arrayOf(ComponentName(context, MainActivity::class.java))
    val worked = send != null && runCatching { context.startActivity(Intent.createChooser(send, null).putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, mine)) }.isSuccess
    if (!worked) Toast.makeText(context, R.string.report_failed, Toast.LENGTH_LONG).show()
}
