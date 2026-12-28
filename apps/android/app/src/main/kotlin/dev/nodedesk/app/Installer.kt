package dev.nodedesk.app

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.content.pm.PackageInstaller.SessionParams
import android.content.pm.PackageManager
import android.os.Build.VERSION.SDK_INT
import android.os.Build.VERSION_CODES
import android.os.Handler
import android.os.storage.StorageManager
import androidx.core.content.IntentCompat
import androidx.core.content.pm.PackageInfoCompat
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

/** The SHA-256 of the certificate of all published versions. Its SHA-1 is in docs/releases.md. */
private const val OURS = "5869f0a25c266d9923071a3f8545259ab559e38aea21faf2c5cb196283f4a52b"

/** PackageInstaller.EXTRA_DEVELOPER_VERIFICATION_FAILURE_REASON, which came with Android 16.1. */
private const val UNVERIFIED = "android.content.pm.extra.DEVELOPER_VERIFICATION_FAILURE_REASON"

/** The phone could not ask whether it knows the maker of the app. */
private const val NOBODY_ASKED = 1

/**
 * What an answer of Android means. [unverified] is its number if it does not know the maker of the app. `null` if the
 * new version is there: whoever could hear that is gone already.
 */
fun reply(status: Int, unverified: Int?): Reply? = when (status) {
    PackageInstaller.STATUS_SUCCESS -> null
    PackageInstaller.STATUS_PENDING_USER_ACTION -> Reply.Asks
    PackageInstaller.STATUS_FAILURE_ABORTED -> when (unverified) {
        null -> Reply.No
        NOBODY_ASKED -> Reply.Failed(Fault.NoInternet)
        else -> Reply.Failed(Fault.Blocked)
    }
    PackageInstaller.STATUS_FAILURE_BLOCKED -> Reply.Failed(Fault.Blocked)
    PackageInstaller.STATUS_FAILURE_CONFLICT -> Reply.Failed(Fault.OtherCopy)
    PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> Reply.Failed(Fault.Unfit)
    PackageInstaller.STATUS_FAILURE_STORAGE -> Reply.Failed(Fault.NoRoom)
    else -> Reply.Failed(Fault.Android)
}

/** Gives new versions to Android. [reply] hears its answers, on the main thread. */
class Installer(private val app: Context, private val main: Handler, private val reply: (Reply) -> Unit) : Installs {
    private val work = Executors.newSingleThreadExecutor()
    private val packages = app.packageManager
    private val folder = File(app.cacheDir, "updates")

    /** What Android wants to ask the person. */
    var question: Intent? = null
        private set

    /** The present installation. Answers to earlier ones do not count. */
    @Volatile private var session = -1

    override val copy = if (published() || BuildConfig.NEWS != null) Copy(BuildConfig.VERSION_NAME, SDK_INT, folder.path, BuildConfig.NEWS, BuildConfig.NEWS_KEY) else null

    @OptIn(ExperimentalStdlibApi::class)
    private fun published() = packages.hasSigningCertificate(app.packageName, OURS.hexToByteArray(), PackageManager.CERT_INPUT_SHA256)

    override fun allowed() = packages.canRequestPackageInstalls()

    override fun room(bytes: Long, answer: (Boolean) -> Unit) = work.execute {
        val storage = app.getSystemService(StorageManager::class.java)
        // Android can make room by emptying what other apps can do without.
        val free = runCatching { storage.getAllocatableBytes(storage.getUuidForPath(app.cacheDir)) }.getOrElse { app.cacheDir.usableSpace }
        main.post { answer(free >= bytes) }
    }

    override fun clean() = work.execute {
        folder.deleteRecursively()
        endAll()
    }

    /** What was begun and never came to an end takes up space. */
    private fun endAll() = packages.packageInstaller.run { mySessions.forEach { runCatching { abandonSession(it.sessionId) } } }

    override fun begin(file: String, version: String) = work.execute {
        session = -1
        endAll()
        val fault = if (!fits(File(file), version)) Fault.Wrong else runCatching { give(File(file)) }.exceptionOrNull()?.let {
            when (it) {
                is IOException -> Fault.NoRoom
                is SecurityException -> Fault.Blocked
                else -> Fault.Android
            }
        }
        if (fault != null) main.post { reply(Reply.Failed(fault)) }
    }

    /** The signature has proved it already. If Android cannot read the file here, it decides later. */
    private fun fits(file: File, version: String): Boolean {
        val new = packages.getPackageArchiveInfo(file.path, 0) ?: return true
        val mine = packages.getPackageInfo(app.packageName, 0)
        return new.packageName == app.packageName && new.versionName == version &&
            PackageInfoCompat.getLongVersionCode(new) > PackageInfoCompat.getLongVersionCode(mine)
    }

    private fun give(file: File) {
        val params = SessionParams(SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(app.packageName)
            setSize(file.length())
            setInstallReason(PackageManager.INSTALL_REASON_USER)
            // Android asks nevertheless if it wants to.
            if (SDK_INT >= VERSION_CODES.S) setRequireUserAction(SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val installer = packages.packageInstaller
        val id = installer.createSession(params)
        installer.openSession(id).use { open ->
            open.openWrite("app", 0, file.length()).use { out ->
                file.inputStream().use { it.copyTo(out, 1 shl 16) }
                open.fsync(out)
            }
            // Android writes its answer into it, so it must not be fixed.
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (SDK_INT >= VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
            val answer = PendingIntent.getBroadcast(app, id, Intent(app, InstallAnswers::class.java), flags)
            session = id
            open.commit(answer.intentSender)
        }
    }

    fun answer(answer: Intent) {
        if (answer.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1) != session) return
        question = IntentCompat.getParcelableExtra(answer, Intent.EXTRA_INTENT, Intent::class.java)
        val unverified = if (answer.hasExtra(UNVERIFIED)) answer.getIntExtra(UNVERIFIED, 0) else null
        reply(answer.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE), unverified)?.let(reply)
    }
}

/** Android can only answer to something that is in the manifest. */
class InstallAnswers : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        (context.applicationContext as? NodeDesk)?.installer?.answer(intent)
    }
}
