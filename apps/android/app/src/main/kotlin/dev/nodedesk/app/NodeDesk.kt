package dev.nodedesk.app

import android.Manifest.permission.RECORD_AUDIO
import android.annotation.SuppressLint
import android.app.Application
import android.app.KeyguardManager
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.hardware.display.DisplayManager
import android.media.AudioManager
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.os.SystemClock
import android.provider.Settings
import android.view.Display.DEFAULT_DISPLAY
import android.view.ViewConfiguration
import android.widget.Toast
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlin.math.max
import kotlin.math.roundToInt

/** After so many milliseconds in the background the connection ends. */
private const val AWAY = 10 * 60 * 1000L

/** So many seconds the main thread may need to put a picture onto the clipboard. */
private const val PATIENCE = 5L

/** ClipDescription.EXTRA_IS_REMOTE_DEVICE, which older versions of Android ignore. */
private const val FROM_ANOTHER_DEVICE = "android.content.extra.IS_REMOTE_DEVICE"

/** Stays the same when NodeDesk is installed again. Nobody can tell from it which phone it is. */
fun machine(phone: String, app: String) =
    MessageDigest.getInstance("SHA-256").digest((phone + app).toByteArray()).take(8).joinToString("") { "%02x".format(it) }

private class PhoneClock(private val main: Handler) : Clock {
    override val now get() = SystemClock.elapsedRealtime()
    override val today get() = System.currentTimeMillis()
    override fun later(time: Long, what: () -> Unit): () -> Unit {
        val run = Runnable(what)
        main.postDelayed(run, time)
        return { main.removeCallbacks(run) }
    }
}

/** Starts the engine and holds what must survive when the pages are closed. */
class NodeDesk : Application() {
    /** `null` if the library is missing. */
    var model: Model? = null
        private set

    /** `null` in the same case. */
    var installer: Installer? = null
        private set

    /** The messages of Android about files. */
    val messenger by lazy { Messenger(this) }

    private val main = Handler(Looper.getMainLooper())
    private val leave = Runnable { model?.leaveAll() }
    private var awaySince: Long? = null

    private val connectivity by lazy { getSystemService(ConnectivityManager::class.java) }
    private var networks: Networks<Network, List<Any?>>? = null

    private val storage = Storage(this)
    private val pictures = Pictures(this)
    private val reading = Executors.newSingleThreadExecutor()

    private fun talk(engine: Engine, choices: Choices, clock: Clock) =
        Talk(BothEars(ears(this), PcEars(engine, sound(this)) { main.post(it) }) { choices.writes }, clock)

    override fun onCreate() {
        super.onCreate()
        val engine = engine(this) ?: return
        val google = Google(this)
        engine.start(this, noBackupFilesDir.path, deviceName(), machine(phone(), packageName), downloads, google, storage, ::arrived, BuildConfig.GOOGLE)
        reading.execute(pictures::forget)
        val choices = Choices(getSharedPreferences("choices", MODE_PRIVATE), ViewConfiguration.getLongPressTimeout() / 1000f)
        val reply = { it: Reply -> model?.updates?.reply(it) ?: Unit }
        val installer = Installer(this, main, reply)
        this.installer = installer
        val clock = PhoneClock(main)
        val updates = Updates(engine, choices, installs(installer, reply), clock)
        val model = Model(engine, google, choices, ::glass, ::copy, savesFiles, updates, ::hasLock, talk(engine, choices, clock), Carrying(messenger, clock), clock) { checkSelfPermission(RECORD_AUDIO) == PERMISSION_GRANTED }
        engine.listen { json -> told(json)?.let { main.post { model.on(it.event, it.pc) } } }
        this.model = model
        model.on(Event.Settings)
        val first = connectivity.activeNetwork
        val networks = Networks<Network, List<Any?>>(first, engine::networkChanged)
        this.networks = networks
        model.network(first != null)
        model.metered(connectivity.isActiveNetworkMetered)
        connectivity.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = use(network)
            override fun onLost(network: Network) {
                networks.lose()
                model.network(false)
            }
            override fun onLinkPropertiesChanged(network: Network, now: LinkProperties) =
                networks.look(listOf(now.interfaceName, now.linkAddresses.map { "$it" }.toSet(), now.dnsServers))
            // Android asks not to use isActiveNetworkMetered in here, because it may still be about the network before.
            override fun onCapabilitiesChanged(network: Network, now: NetworkCapabilities) =
                model.metered(!now.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED))
        }, main)
        // Android says this when headphones are pulled out or lose their connection. Only Android can say it.
        registerReceiver(object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = model.unplugged()
        }, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
    }

    private fun use(network: Network) {
        networks?.use(network)
        model?.network(true)
    }

    /** Sends what the person chose to the PC with the id [to], or in the old way to the one on the screen if that is `null`. */
    fun send(to: String?, chosen: List<Uri>) {
        if (to != null) {
            if (chosen.isNotEmpty()) reading.execute {
                val (files, unread) = storage.read(chosen)
                main.post { if (model?.giveFiles(to, files, unread, chosen.size > MAX_FILES) != true) close(files) }
            }
            return
        }
        val remote = model?.remote
        if (remote == null) {
            // Android has ended the app meanwhile, or the connection. The list has no place for notices.
            if (chosen.isNotEmpty()) Toast.makeText(this, R.string.files_no_pc, Toast.LENGTH_LONG).show()
            return
        }
        if (chosen.size > MAX_FILES) model?.notice = R.string.files_many
        reading.execute {
            val (files, unread) = storage.read(chosen)
            main.post { if (model?.takeIf { it.remote === remote }?.sendFiles(files, unread) != true) close(files) }
        }
    }

    /** Sends the picture at this address, which somebody has copied on the phone, to the PC on the screen. */
    fun paste(address: Uri, picture: Pasting) {
        model?.wantsToPaste(picture)
        reading.execute {
            val png = pictures.read(address)
            main.post { model?.give(picture, png) }
        }
    }

    /** Somebody has copied this picture on the PC. The answer says whether it can be pasted here now. */
    private fun arrived(png: ByteArray) = pictures.keep(png) { clip ->
        // Text that was copied before or after it comes on the main thread, and the newest of all has to win.
        val there = CompletableFuture<Boolean>()
        main.post { there.complete(model?.choices?.clipboard == true && copy(clip).also { if (it) model?.arrived() }) }
        there.get(PATIENCE, TimeUnit.SECONDS)
    }

    /** Somebody chooses a PC for files from another app, or does not any more. */
    fun sharing(on: Boolean) {
        if (on) connectivity.activeNetwork?.let(::use)
        model?.sharing(on)
    }

    /** No page is visible any more. */
    fun away() {
        model?.away()
        awaySince = SystemClock.elapsedRealtime()
        main.postDelayed(leave, AWAY)
    }

    /** Somebody sees the app, for the first time or again. */
    fun back() {
        main.removeCallbacks(leave)
        awaySince?.let {
            // Android does not tell an app that it has stopped about every other network.
            connectivity.activeNetwork?.let(::use)
            model?.metered(connectivity.isActiveNetworkMetered)
            // The timer stands still while the phone sleeps.
            if (SystemClock.elapsedRealtime() - it >= AWAY) model?.leaveAll()
        }
        awaySince = null
        model?.back()
    }

    /** The same until somebody resets the phone. */
    @SuppressLint("HardwareIds") // It only leaves the phone as a part of the hash.
    private fun phone() = Settings.Secure.getString(contentResolver, Settings.Secure.ANDROID_ID) ?: UUID.randomUUID().toString()

    /** The other devices show it in their lists. */
    private fun deviceName() =
        Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.trim().orEmpty().ifEmpty { Build.MODEL }

    private fun glass(): Glass {
        val mode = getSystemService(DisplayManager::class.java).getDisplay(DEFAULT_DISPLAY)?.mode ?: return Glass(1920, 60)
        return Glass(max(mode.physicalWidth, mode.physicalHeight), mode.refreshRate.roundToInt())
    }

    private fun hasLock() = getSystemService(KeyguardManager::class.java).isDeviceSecure

    private fun copy(text: String) {
        copy(ClipData.newPlainText(getString(R.string.app_name), text))
    }

    private fun copy(clip: ClipData): Boolean {
        clip.description.extras = PersistableBundle().apply { putBoolean(FROM_ANOTHER_DEVICE, true) }
        // Some phones refuse text that is too long for them.
        return runCatching { getSystemService(ClipboardManager::class.java).setPrimaryClip(clip) }.isSuccess
    }
}
