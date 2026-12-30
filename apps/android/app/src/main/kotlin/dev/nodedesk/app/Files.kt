package dev.nodedesk.app

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.ParcelFileDescriptor
import android.provider.MediaStore.Downloads
import android.provider.MediaStore.MediaColumns.DISPLAY_NAME
import android.provider.MediaStore.MediaColumns.IS_PENDING
import android.provider.OpenableColumns
import androidx.annotation.RequiresApi
import androidx.core.net.toUri
import java.io.File
import java.io.IOException

/** So many files can be sent at once. */
const val MAX_FILES = 500

/** Before that an app needs a permission for the whole storage to get something into Downloads. */
val savesFiles = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q

/**
 * The folder for files that other devices send. Only Android 11 and newer let an app write into it by its path, and
 * without a permission, because everything that it writes there is its own.
 */
@Suppress("DEPRECATION") // The newer ways have no path, and the engine needs one.
val downloads: String? =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS).path else null

/**
 * Those of the addresses from another app that may be opened. NodeDesk can open its own files, so an app that names one
 * of them could get hold of it: only what another app offers counts. [mine] is the name of this app.
 */
fun foreign(addresses: List<Uri>, mine: String) = addresses.filter { foreign(it.scheme, it.authority, mine) }

/** A number of a person may stand before the name of the app, with an @. */
fun foreign(scheme: String?, authority: String?, mine: String) =
    scheme == "content" && !authority.isNullOrEmpty() && !authority.substringAfterLast('@').startsWith(mine)

/** An open file that waits for the engine. */
class Opened(val name: String, val size: Long, val file: Int)

/** The Downloads folder. Android itself deletes what stays incomplete because the app was stopped. */
class Storage(private val context: Context) : Shelf {
    override fun create(name: String, size: Long): String? {
        if (!savesFiles) return null
        val file = ContentValues().apply {
            put(DISPLAY_NAME, name)
            put(IS_PENDING, 1)
        }
        return trying { insert(file) }
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun insert(file: ContentValues) = context.contentResolver.insert(Downloads.EXTERNAL_CONTENT_URI, file)?.toString()

    override fun open(address: String) =
        trying { context.contentResolver.openFileDescriptor(address.toUri(), "w")?.detachFd() } ?: -1

    override fun finish(address: String) = trying {
        val uri = address.toUri()
        val changed = context.contentResolver.update(uri, ContentValues().apply { put(IS_PENDING, 0) }, null, null)
        // Android chooses another name if there is a file with this one.
        if (changed == 1) nameOf(uri) else null
    }

    override fun delete(address: String) {
        trying { context.contentResolver.delete(address.toUri(), null, null) }
    }

    private fun nameOf(uri: Uri) = context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    }

    /**
     * Opens what the person chose, and returns the name of one that does not open. What is not on this phone is
     * fetched first, so this takes as long as that.
     */
    fun read(chosen: List<Uri>): Pair<List<Opened>, String?> {
        var unread: String? = null
        val files = chosen.take(MAX_FILES).mapNotNull { uri ->
            val name = trying { nameOf(uri) } ?: uri.lastPathSegment?.substringAfterLast('/') ?: "file"
            trying { read(uri) }?.let { (size, file) -> Opened(name, size, file) }.also { if (it == null) unread = name }
        }
        return files to unread
    }

    private fun read(uri: Uri): Pair<Long, Int>? {
        val file = context.contentResolver.openFileDescriptor(uri, "r") ?: return null
        // Some apps do not know how large their files are.
        val known = if (file.statSize >= 0) file else copy(file)
        return known.statSize to known.detachFd()
    }

    private fun copy(from: ParcelFileDescriptor): ParcelFileDescriptor {
        val copy = File.createTempFile("send", null, context.cacheDir)
        try {
            ParcelFileDescriptor.AutoCloseInputStream(from).use { input -> copy.outputStream().use { input.copyTo(it) } }
            return ParcelFileDescriptor.open(copy, ParcelFileDescriptor.MODE_READ_ONLY)
        } finally {
            // Whoever has it open can still read it, and nothing stays behind.
            copy.delete()
        }
    }

    /** Other apps and the storage answer here, with any of these. */
    private fun <T> trying(work: () -> T?): T? = try {
        work()
    } catch (_: IOException) {
        null
    } catch (_: RuntimeException) {
        null
    }
}

/** Closes files that nobody wants any more. */
fun close(files: List<Opened>) = files.forEach { ParcelFileDescriptor.adoptFd(it.file).close() }
