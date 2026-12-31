package dev.nodedesk.app

import android.Manifest
import android.app.KeyguardManager
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.graphics.Color
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES
import android.speech.RecognizerIntent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.OpenMultipleDocuments
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.activity.result.contract.ActivityResultContracts.StartIntentSenderForResult
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.net.toUri

private const val TO = "to"
private const val SENT = "sent"

/** What somebody sees of the app: its pages, or the one for files from another app. */
private enum class Sight { Pages, Share }

class MainActivity : ComponentActivity() {
    private val app get() = application as NodeDesk

    /** Known from the beginning, so that an answer also finds the page that Android made anew. */
    private val google = registerForActivityResult(StartIntentSenderForResult()) { app.model?.sheetClosed(it) }
    private val files = registerForActivityResult(OpenMultipleDocuments()) { app.send(to, it) }

    /** The PC that gets the files. Android may stop the app while the person chooses, so it is kept. */
    private var to: String? = null
    private val microphone = registerForActivityResult(RequestPermission()) { allowed ->
        app.model?.run { if (allowed) mayHearNow() else microphoneRefused() }
    }
    private val speech = registerForActivityResult(StartActivityForResult()) {
        app.model?.heard(it.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull())
    }

    private val lock = registerForActivityResult(StartActivityForResult()) { app.model?.lockClosed(it.resultCode == RESULT_OK) }

    /** Without an answer the files go on as well, only without a message. */
    private val messages = registerForActivityResult(RequestPermission()) {}

    /** The files that another app shares, and the PC that got them. */
    private var shared by mutableStateOf<Shared?>(null)
    private var sent by mutableStateOf<String?>(null)
    private var sight: Sight? = null

    /** Android has no answer on this page, so NodeDesk looks for itself. */
    private val permission = registerForActivityResult(StartActivityForResult()) { app.model?.updates?.permitted() }

    override fun onCreate(savedInstanceState: Bundle?) {
        val dark = SystemBarStyle.dark(Color.TRANSPARENT)
        enableEdgeToEdge(dark, dark)
        super.onCreate(savedInstanceState)
        to = savedInstanceState?.getString(TO)
        shared = shared(intent, packageName)
        sent = savedInstanceState?.getString(SENT)
        volumeControlStream = AudioManager.STREAM_MUSIC
        setContent {
            val choices = app.model?.choices
            val light = choices?.shade?.light() == true
            // The clock and the battery have to be seen on the page behind them.
            val bright = light && app.model?.page != Page.Remote
            LaunchedEffect(bright) {
                val bars = if (bright) SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT) else SystemBarStyle.dark(Color.TRANSPARENT)
                enableEdgeToEdge(bars, bars)
            }
            Look(choices?.wallpaper == true, choices?.vibration != false, light) {
                val model = app.model
                val files = shared
                if (model != null && files != null && model.account.state == AccountState.In) SharePage(model, files, sent, ::give, ::close)
                else Pages(model, ::choose, ::listen) {
                    model?.androidAsks()
                    microphone.launch(Manifest.permission.RECORD_AUDIO)
                }
            }
            val carries = app.model?.run { carrying.on && page != Page.Remote } == true
            LaunchedEffect(carries) { if (carries) askForMessages() }
            val sheet = app.model?.sheet
            LaunchedEffect(sheet) {
                if (sheet != null) {
                    app.model?.sheetOpens()
                    google.launch(sheet)
                }
            }
            val unlocking = app.model?.unlocking == true
            LaunchedEffect(unlocking) { if (unlocking) unlock() }
            val page = app.model?.updates?.page
            LaunchedEffect(page) { if (page != null) open(page) }
        }
    }

    /** Another app shares files while this page is there already. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val files = shared(intent, packageName) ?: return
        shared = files
        sent = null
        if (sight != null) see(Sight.Share)
    }

    /** They are opened at once, because Android lets NodeDesk do that only while this page is there. */
    private fun give(to: String) {
        sent = to
        app.send(to, shared?.files.orEmpty())
    }

    /** Back to the other app, or to the pages if this was one of them before. */
    private fun close() {
        if (shared(intent, packageName) != null) return finish()
        shared = null
        if (sight != null) see(Sight.Pages)
    }

    private fun see(now: Sight?) {
        if (now == sight) return
        val before = sight
        sight = now
        when (before) {
            Sight.Pages -> app.away()
            Sight.Share -> app.sharing(false)
            null -> {}
        }
        when (now) {
            Sight.Pages -> app.back()
            Sight.Share -> app.sharing(true)
            null -> {}
        }
    }

    /** Asked once, when files are on their way for the first time. */
    private fun askForMessages() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PERMISSION_GRANTED) return
        if (app.model?.choices?.firstTime("messages") == true) messages.launch(Manifest.permission.POST_NOTIFICATIONS)
    }

    /** Android asks for the finger, the face or the PIN. NodeDesk only hears whether that was right. */
    private fun unlock() {
        app.model?.lockShown()
        // The newer way needs a permission and does not know the PIN on Android 9 and 10.
        @Suppress("DEPRECATION")
        val page = getSystemService(KeyguardManager::class.java).createConfirmDeviceCredentialIntent(getString(R.string.lock_title), null)
        if (page == null || runCatching { lock.launch(page) }.isFailure) app.model?.lockClosed(false)
    }

    /** Some phones do not have the page for the permission. */
    private fun open(page: AndroidPage) {
        val worked = runCatching {
            when (page) {
                AndroidPage.Permission -> permission.launch(Intent(ACTION_MANAGE_UNKNOWN_APP_SOURCES, "package:$packageName".toUri()))
                AndroidPage.Question -> startActivity(checkNotNull(app.installer?.question))
            }
        }.isSuccess
        app.model?.updates?.opened(page, worked)
    }

    /** Every phone should have the page of Android for this. */
    private fun choose(to: String?) {
        this.to = to
        runCatching { files.launch(arrayOf("*/*")) }.onFailure { app.model?.notice = R.string.failed }
    }

    /** The phone has its own page for speaking. NodeDesk only gets the text. */
    private fun listen() {
        val ask = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_PROMPT, getString(R.string.helper_field))
        app.model?.listen()
        runCatching { speech.launch(ask) }.onFailure {
            app.model?.heard(null)
            app.model?.notice = R.string.notice_no_speech
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(TO, to)
        outState.putString(SENT, sent)
    }

    override fun onStart() {
        super.onStart()
        see(if (shared == null) Sight.Pages else Sight.Share)
    }

    override fun onResume() {
        super.onResume()
        app.model?.looksForLock()
        app.model?.updates?.front(true)
    }

    override fun onPause() {
        app.model?.updates?.front(false)
        super.onPause()
    }

    override fun onStop() {
        see(null)
        super.onStop()
    }
}
