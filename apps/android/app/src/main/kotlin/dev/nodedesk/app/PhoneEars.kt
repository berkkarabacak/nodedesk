package dev.nodedesk.app

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognitionService
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.util.Log

/** A sentence is over after so many milliseconds without a word. */
private const val BREAK = 1_200

/** What Android calls quiet and loud, in decibels. */
private const val LOW = -2f
private const val HIGH = 10f

/** The apps that do this best come first. Some makers put one of their own first that only works in their own apps. */
private val GOOD = listOf("com.google.android.googlequicksearchbox", "com.google.android.tts", "com.google.android.as")

/** In which order the services of a phone are tried. The one that the phone would take itself has no number before the others. */
fun <T> sorted(services: List<T>, app: (T) -> String): List<T> = services.sortedBy { GOOD.indexOf(app(it)).takeIf { at -> at >= 0 } ?: GOOD.size }

/** One way to listen. [long]: many sentences in a row without a gap. Only newer phones can do that, and not all of them. */
private class Way(val service: ComponentName?, val long: Boolean)

/** The service for speech that is on this phone. NodeDesk does not keep or send any sound itself. */
class PhoneEars(private val context: Context) : Ears {
    /** `null` until somebody wants to speak: the person can install or remove a service at any time. */
    private var ways: List<Way>? = null
    private var way = 0

    /** The present way has understood something in this language, so a failure is not its fault. */
    private var works = false
    private var spoken: String? = null

    /** One of the ways that were tried needs the internet, which is the most useful thing to say. */
    private var offline = false
    private var ears: SpeechRecognizer? = null

    /** The one that gets what [ears] say. */
    private var listener: Listener? = null

    /** The last time ended well, so the same ones can listen again. That is quicker, and fewer words get lost. */
    private var again = false

    private fun services() = context.packageManager.queryIntentServices(Intent(RecognitionService.SERVICE_INTERFACE), 0)
        .mapNotNull { it.serviceInfo }.filter { it.exported && it.enabled }.map { ComponentName(it.packageName, it.name) }

    override val there get() = SpeechRecognizer.isRecognitionAvailable(context) || services().isNotEmpty()

    private fun ways(): List<Way> {
        val services = sorted(services()) { it.packageName }.ifEmpty { listOf(null) }
        return services.flatMap { if (Build.VERSION.SDK_INT >= 33) listOf(Way(it, true), Way(it, false)) else listOf(Way(it, false)) }
    }

    override fun begin(language: String?, hearing: Hearing) {
        if (language != spoken) works = false
        spoken = language
        val ways = ways ?: ways().also { ways = it }
        val now = ways[way]
        if (!again) close()
        again = false
        val ears = ears ?: runCatching { if (now.service == null) SpeechRecognizer.createSpeechRecognizer(context) else SpeechRecognizer.createSpeechRecognizer(context, now.service) }
            .getOrNull() ?: return hearing.over(Deaf.Unable)
        this.ears = ears
        ears.setRecognitionListener(Listener(hearing, language).also { listener = it })
        runCatching { ears.startListening(order(language, now.long)) }.onFailure { failed(language, hearing, Deaf.Other) }
    }

    private fun order(language: String?, long: Boolean) = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
        putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, context.packageName)
        putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
        putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
        putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, BREAK)
        if (language != null) putExtra(RecognizerIntent.EXTRA_LANGUAGE, language)
        if (Build.VERSION.SDK_INT >= 33) {
            putExtra(RecognizerIntent.EXTRA_ENABLE_FORMATTING, RecognizerIntent.FORMATTING_OPTIMIZE_QUALITY)
            if (long) putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS)
        }
    }

    /** If it never worked in this way, the next one is tried at once. The log has no word of what was said. */
    private fun failed(language: String?, hearing: Hearing, why: Deaf) {
        if (works) return hearing.over(why)
        offline = offline || why == Deaf.Network
        if (way >= ways.orEmpty().lastIndex) {
            // The next time begins with the best one again.
            val says = if (offline) Deaf.Network else why
            way = 0
            ways = null
            offline = false
            return hearing.over(says)
        }
        way++
        close()
        Log.i("NodeDesk", "Speech: way $way did not work ($why), the next one is tried.")
        begin(language, hearing)
    }

    override fun finish() {
        ears?.stopListening()
    }

    override fun drop() = close()

    private fun close() {
        listener = null
        again = false
        ears?.run {
            cancel()
            destroy()
        }
        ears = null
    }

    private inner class Listener(private val hearing: Hearing, private val language: String?) : RecognitionListener {
        private val counts get() = listener === this
        private fun text(results: Bundle?) = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty()

        override fun onReadyForSpeech(params: Bundle?) {
            if (counts) hearing.ready()
        }

        override fun onRmsChanged(rmsdB: Float) {
            if (counts) hearing.loud((rmsdB - LOW) / (HIGH - LOW))
        }

        override fun onPartialResults(partialResults: Bundle?) {
            val text = text(partialResults)
            if (!counts || text.isBlank()) return
            works = true
            hearing.partly(text)
        }

        override fun onSegmentResults(segmentResults: Bundle) {
            if (!counts) return
            works = true
            hearing.certain(text(segmentResults))
        }

        override fun onEndOfSegmentedSession() {
            if (counts) over(null)
        }

        private fun over(why: Deaf?) {
            again = true
            hearing.over(why)
        }

        override fun onResults(results: Bundle?) {
            if (!counts) return
            works = true
            hearing.certain(text(results))
            if (counts) over(null)
        }

        override fun onError(error: Int) {
            if (!counts) return
            Log.i("NodeDesk", "Speech ended with $error.")
            when (val why = deaf(error)) {
                // It has listened, so this way works.
                Deaf.Quiet -> over(why)
                else -> failed(language, hearing, why)
            }
        }

        override fun onBeginningOfSpeech() {}
        override fun onBufferReceived(buffer: ByteArray?) {}
        override fun onEndOfSpeech() {}
        override fun onEvent(eventType: Int, params: Bundle?) {}
    }
}

/** What an error of Android means for the person. */
fun deaf(error: Int): Deaf = when (error) {
    SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> Deaf.Quiet
    SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT, SpeechRecognizer.ERROR_SERVER, SpeechRecognizer.ERROR_SERVER_DISCONNECTED -> Deaf.Network
    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> Deaf.Refused
    SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED, SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE -> Deaf.Unable
    else -> Deaf.Other
}
