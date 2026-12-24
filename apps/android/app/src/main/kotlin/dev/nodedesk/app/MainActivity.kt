package dev.nodedesk.app

import android.graphics.Color
import android.media.AudioManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.OpenMultipleDocuments
import androidx.activity.result.contract.ActivityResultContracts.StartIntentSenderForResult
import androidx.compose.runtime.LaunchedEffect

class MainActivity : ComponentActivity() {
    private val app get() = application as NodeDesk

    /** Known from the beginning, so that an answer also finds the page that Android made anew. */
    private val google = registerForActivityResult(StartIntentSenderForResult()) { app.model?.sheetClosed(it) }
    private val files = registerForActivityResult(OpenMultipleDocuments()) { app.send(it) }

    override fun onCreate(savedInstanceState: Bundle?) {
        val dark = SystemBarStyle.dark(Color.TRANSPARENT)
        enableEdgeToEdge(dark, dark)
        super.onCreate(savedInstanceState)
        volumeControlStream = AudioManager.STREAM_MUSIC
        setContent {
            Look { Pages(app.model, ::choose) }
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

    override fun onStart() {
        super.onStart()
        app.back()
    }

    override fun onStop() {
        app.away()
        super.onStop()
    }
}
