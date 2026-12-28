package dev.nodedesk.app

import android.Manifest
import android.content.Intent
import android.graphics.Color
import android.media.AudioManager
import android.os.Bundle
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

class MainActivity : ComponentActivity() {
    private val app get() = application as NodeDesk

    /** Known from the beginning, so that an answer also finds the page that Android made anew. */
    private val google = registerForActivityResult(StartIntentSenderForResult()) { app.model?.sheetClosed(it) }
    private val files = registerForActivityResult(OpenMultipleDocuments()) { app.send(it) }
    private val microphone = registerForActivityResult(RequestPermission()) { allowed ->
        app.model?.run { if (allowed) microphone(true) else microphoneRefused() }
    }
    private val speech = registerForActivityResult(StartActivityForResult()) {
        app.model?.heard(it.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull())
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        val dark = SystemBarStyle.dark(Color.TRANSPARENT)
        enableEdgeToEdge(dark, dark)
        super.onCreate(savedInstanceState)
        volumeControlStream = AudioManager.STREAM_MUSIC
        setContent {
            val choices = app.model?.choices
            Look(choices?.wallpaper == true, choices?.vibration != false) {
                Pages(app.model, ::choose, ::listen) {
                    app.model?.androidAsks()
                    microphone.launch(Manifest.permission.RECORD_AUDIO)
                }
            }
            val sheet = app.model?.sheet
            LaunchedEffect(sheet) {
                if (sheet != null) {
                    app.model?.sheetOpens()
                    google.launch(sheet)
                }
            }
        }
    }

    /** Every phone should have the page of Android for this. */
    private fun choose() {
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

    override fun onStart() {
        super.onStart()
        app.back()
    }

    override fun onStop() {
        app.away()
        super.onStop()
    }
}
