package dev.nodedesk.app

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper

/** The microphone of the phone, for [Tape]. */
class PhoneSound private constructor(private val recorder: AudioRecord) : Sound {
    override fun read(piece: ByteArray): Boolean {
        var at = 0
        while (at < piece.size) {
            val got = recorder.read(piece, at, piece.size - at)
            if (got <= 0) return false
            at += got
        }
        return true
    }

    override fun close() {
        runCatching { recorder.stop() }
        recorder.release()
    }

    companion object {
        /** `null` if the phone does not give it to us. */
        @SuppressLint("MissingPermission") // Whoever has not allowed it gets the question first, see Model.switchTalk.
        fun open(): Sound? {
            val least = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
            if (least <= 0) return null
            val recorder = runCatching {
                AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(least, 10 * PIECE_BYTES))
            }.getOrNull() ?: return null
            if (recorder.state == AudioRecord.STATE_INITIALIZED) runCatching { recorder.startRecording() }
            if (recorder.recordingState == AudioRecord.RECORDSTATE_RECORDING) return PhoneSound(recorder)
            recorder.release()
            return null
        }
    }
}

/** Some speech services beep when they begin and when they end. Nothing plays on the phone in that moment. */
class Hush(context: Context) {
    private val audio = context.getSystemService(AudioManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private var on = false
    private val back = Runnable { back() }

    fun moment() {
        if (!on) {
            // Whoever has turned the sound off keeps it off.
            if (audio.isStreamMute(AudioManager.STREAM_MUSIC)) return
            on = runCatching { audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_MUTE, 0) }.isSuccess
        }
        main.removeCallbacks(back)
        main.postDelayed(back, 900)
    }

    private fun back() {
        if (!on) return
        on = false
        runCatching { audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_UNMUTE, 0) }
    }
}
