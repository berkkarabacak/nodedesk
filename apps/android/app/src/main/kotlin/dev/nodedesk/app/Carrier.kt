package dev.nodedesk.app

import android.Manifest
import android.app.DownloadManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
import android.media.MediaScannerConnection
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

/** So many milliseconds files may wait for another device before Android may stop the app again. */
const val WAITS = 3 * 60 * 1000L

/** Keeps the app alive while nobody sees it. */
interface Porter {
    /** Files are on their way, and [job] is the one to show. False if Android does not allow it now. */
    fun carry(job: Giving): Boolean
    fun rest()

    /** Something is over, and nobody sees the app. */
    fun tell(past: Given)

    /** Files have come to this phone, so the gallery and the other apps should find them. */
    fun came()
}

/** For tests, and for the pages of a phone app that is not complete. */
object NoPorter : Porter {
    override fun carry(job: Giving) = false
    override fun rest() {}
    override fun tell(past: Given) {}
    override fun came() {}
}

/**
 * Decides how long the app has to stay alive for files. While something moves it always has to. What only waits for
 * another device gets [WAITS], because nobody knows whether that one ever comes.
 */
class Carrying(private val porter: Porter, private val clock: Clock) {
    /** Files go on although nobody sees the app. */
    var on by mutableStateOf(false)
        private set

    private var post = Event.Post()

    /** Those that wait, and since when they do. */
    private var waiting = emptySet<String>()
    private var since = 0L
    private var stop = {}

    fun on(next: Event.Post) {
        // Also if something has moved until now.
        val going = (post.jobs + next.jobs).any { it.step != Phase.Waiting }
        post = next
        // Somebody wants these to wait, or they have to wait for days.
        val now = next.jobs.filter { it.step == Phase.Waiting && it.why != Holds.Paused && it.why != Holds.Older }.map { it.id }.toSet()
        if (going || !waiting.containsAll(now)) since = clock.now
        waiting = now
        look()
    }

    /** Somebody sees the app again, so Android allows more, and people expect that it is tried. */
    fun again() {
        since = clock.now
        look()
    }

    private fun look() {
        stop()
        stop = {}
        val going = post.jobs.find { it.step != Phase.Waiting }
        val left = since + WAITS - clock.now
        val job = going ?: post.jobs.find { it.id in waiting && left > 0 }
        if (going == null && job != null) stop = clock.later(left, ::look)
        if (job == null && on) porter.rest()
        on = job != null && porter.carry(job)
    }

    /** This is over, and nobody sees the app. */
    fun tell(past: Given) = porter.tell(past)

    fun came() = porter.came()
}

private const val MOVING = "moving"
private const val ARRIVED = "arrived"
private const val CARRIES = 1

/** Changes that come faster than this are left out. Android would throw some of them away, perhaps the last one. */
private const val PAUSE = 1000L

/** The messages of Android about files, and the service that keeps the app alive. */
class Messenger(private val app: NodeDesk) : Porter {
    private val messages = app.getSystemService(NotificationManager::class.java)
    private var shown = 0L
    private var last: Pair<String, Phase>? = null

    init {
        messages.createNotificationChannel(NotificationChannel(MOVING, app.getString(R.string.channel_moving), NotificationManager.IMPORTANCE_LOW))
        messages.createNotificationChannel(NotificationChannel(ARRIVED, app.getString(R.string.channel_arrived), NotificationManager.IMPORTANCE_DEFAULT))
    }

    override fun carry(job: Giving): Boolean {
        val now = SystemClock.elapsedRealtime()
        Carrier.job = job
        if (Carrier.runs) {
            val same = last == job.id to job.step
            if (same && now - shown < PAUSE) return true
            shown = now
            last = job.id to job.step
            if (allowed) messages.notify(CARRIES, about(job))
            return true
        }
        // While nobody sees the app, Android does not allow it.
        return runCatching { app.startService(Intent(app, Carrier::class.java)) }.isSuccess.also { Carrier.runs = it }
    }

    override fun rest() = Carrier.end()

    private val allowed get() = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
        app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PERMISSION_GRANTED

    fun about(job: Giving?): Notification {
        val lines = job?.let { words(it) }
        val build = message(MOVING, lines?.title?.text(app) ?: app.getString(R.string.app_name), lines?.text?.text(app).orEmpty(), open())
            .setOngoing(true).setOnlyAlertOnce(true).setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
        if (job != null && job.step != Phase.Waiting) build.setProgress(100, if (job.size > 0) (job.bytes * 100 / job.size).toInt() else 0, job.size == 0L)
        return build.build()
    }

    override fun tell(past: Given) {
        if (!allowed) return
        val lines = ended(past, app.getString(R.string.ago_now))
        // The folder has everything, also when several came one after the other.
        val open = if (past.out || past.bad) open() else open(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS))
        messages.notify(past.id, CARRIES + 1, message(ARRIVED, lines.title.text(app), lines.text.text(app), open).setAutoCancel(true).build())
    }

    /** Android does not notice what the engine writes. It looks through the folder, also for what is gone from it. */
    override fun came() {
        downloads?.let { MediaScannerConnection.scanFile(app, arrayOf(it), null, null) }
    }

    private fun message(channel: String, title: String, text: String, open: PendingIntent) = NotificationCompat.Builder(app, channel)
        .setSmallIcon(R.drawable.ic_files).setContentTitle(title).setContentText(text).setStyle(NotificationCompat.BigTextStyle().bigText(text)).setContentIntent(open)

    private fun open(what: Intent = Intent(app, MainActivity::class.java)) =
        PendingIntent.getActivity(app, 0, what.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE)
}

/** It does nothing itself. While it is there, Android lets the engine work although nobody sees the app. */
class Carrier : Service() {
    private var awake: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        here = this
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val messenger = (application as NodeDesk).messenger
        // Android 15 and newer refuse it after six hours a day.
        val begun = runs && runCatching { ServiceCompat.startForeground(this, CARRIES, messenger.about(job), FOREGROUND_SERVICE_TYPE_DATA_SYNC) }.isSuccess
        if (!begun) end()
        else if (awake == null) awake = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "nodedesk:files").apply { acquire(LONGEST) }
        return START_NOT_STICKY
    }

    /** Android 15 and newer give it six hours a day. */
    override fun onTimeout(startId: Int, fgsType: Int) = end()

    override fun onDestroy() {
        awake?.takeIf { it.isHeld }?.release()
        here = null
        runs = false
        super.onDestroy()
    }

    companion object {
        private const val LONGEST = 6 * 60 * 60 * 1000L

        /** It was asked for and nobody has ended it. Only the main thread touches these. */
        var runs = false
        var job: Giving? = null
        private var here: Carrier? = null

        fun end() {
            runs = false
            // If it is still about to begin, it ends itself then.
            here?.let {
                ServiceCompat.stopForeground(it, ServiceCompat.STOP_FOREGROUND_REMOVE)
                it.stopSelf()
            }
        }
    }
}

/** Without a page there is no [text] of Compose. */
fun Words.text(context: Context): String = context.getString(id, *Array(about.size) { n -> about[n].let { if (it is Words) it.text(context) else it } })

fun List<Words>.text(context: Context) = joinToString(" ") { it.text(context) }
