package dev.nodedesk.app

import android.content.ClipData
import android.content.Context
import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.net.Uri
import androidx.core.content.FileProvider
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import kotlin.math.sqrt

/** A larger picture is made smaller before it goes to the PC. The whole screen of a phone has fewer pixels. */
private const val MAX_PIXELS = 4_000_000

/** Whoever pastes a picture of the PC later than this many milliseconds after a new start of the app gets nothing. */
private const val DAY = 24 * 60 * 60 * 1000L

/** The largest size with the same shape that may go to the PC. */
fun within(width: Int, height: Int): Pair<Int, Int> {
    val part = sqrt(MAX_PIXELS / (width.toDouble() * height)).coerceAtMost(1.0)
    return (width * part).toInt().coerceAtLeast(1) to (height * part).toInt().coerceAtLeast(1)
}

/** Pictures that somebody copied, here or on the PC. Reading and keeping them takes a moment. */
class Pictures(private val context: Context) {
    /** res/xml/copied.xml lets other apps read what is in here, but only what they paste. */
    private val folder get() = File(context.cacheDir, "copied")

    /** The picture at this address, which another app has copied, as PNG. */
    fun read(address: Uri): ByteArray? = trying {
        val source = ImageDecoder.createSource(context.contentResolver, address)
        val picture = ImageDecoder.decodeBitmap(source) { decoder, about, _ ->
            val (width, height) = within(about.size.width, about.size.height)
            decoder.setTargetSize(width, height)
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
        }
        ByteArrayOutputStream().also { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
    }

    /** [put] brings it onto the clipboard and says whether that worked. Only the newest one is kept. */
    fun keep(png: ByteArray, put: (ClipData) -> Boolean): Boolean {
        val file = File(folder, "NodeDesk-${System.currentTimeMillis()}.png")
        val there = trying {
            folder.mkdirs()
            file.writeBytes(png)
            val address = FileProvider.getUriForFile(context, "${context.packageName}.copied", file)
            put(ClipData.newUri(context.contentResolver, context.getString(R.string.app_name), address))
        } == true
        if (there) clean { it != file } else file.delete()
        return there
    }

    /** One that nobody has copied over for a day is not on anybody's mind any more. */
    fun forget() = clean { it.lastModified() < System.currentTimeMillis() - DAY }

    private fun clean(old: (File) -> Boolean) {
        folder.listFiles().orEmpty().filter(old).forEach { it.delete() }
    }

    /** Another app answers here, with any of these. */
    private fun <T> trying(work: () -> T?): T? = try {
        work()
    } catch (_: IOException) {
        null
    } catch (_: RuntimeException) {
        null
    }
}
