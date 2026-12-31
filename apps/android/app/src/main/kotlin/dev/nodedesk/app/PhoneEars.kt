package dev.nodedesk.app

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.media.AudioFormat
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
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

/** Somebody has spoken for so many milliseconds, and the service has understood nothing: it does not get our sound. */
private const val DEAF = 1_500

/** The same while it does not even end. It may only be slow. */
private const val STUCK = 6_000

/**
 * One way to listen. [tape]: NodeDesk takes up the sound itself and passes it on, so nothing is lost and nothing is
 * heard when the service begins anew. [long]: many sentences in a row without a gap. Only newer phones can do these,
 * and not all of them.
 */
private class Way(val service: ComponentName?, val tape: Boolean, val long: Boolean)

/**
 * The service for speech that is on this phone. NodeDesk keeps the sound only in memory, for the moment until the service
 * has it, and sends it nowhere itself. [open] opens the microphone.
 */
class PhoneEars(private val context: Context, private val open: () -> Sound? = PhoneSound::open) : Ears {
    private val main = Handler(Looper.getMainLooper())
    private val hush = Hush(context)

    /** From the first tap to the second, whatever the service does. */
    private var tape: Tape? = null
    private var hearing: Hearing? = null
    private var pipe: ParcelFileDescriptor? = null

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
        if (Build.VERSION.SDK_INT < 33) return services.map { Way(it, tape = false, long = false) }
        // The sound that we take up ourselves first, with every service. It is the only way without a gap and without a beep.
        return listOf(true, false).flatMap { tape -> services.flatMap { listOf(Way(it, tape, true), Way(it, tape, false)) } }
    }

    override fun begin(language: String?, hearing: Hearing) {
        if (language != spoken) works = false
        spoken = language
        val ways = ways ?: ways().also { ways = it }
        val now = ways[way]
        this.hearing = hearing
        if (!again) shut()
        again = false
        val ears = ears ?: runCatching { if (now.service == null) SpeechRecognizer.createSpeechRecognizer(context) else SpeechRecognizer.createSpeechRecognizer(context, now.service) }
            .getOrNull() ?: return hearing.over(Deaf.Unable)
        this.ears = ears
        ears.setRecognitionListener(Listener(hearing, language).also { listener = it })
        val sound = if (now.tape) pour() ?: return failed(language, hearing, Deaf.Other) else null
        if (!now.tape) unroll()
        hush.moment()
        runCatching { ears.startListening(order(language, now.long, sound)) }.onFailure { failed(language, hearing, Deaf.Other) }
    }

    /** The end of a pipe out of which our own sound comes. */
    private fun pour(): ParcelFileDescriptor? {
        val tape = tape ?: open()?.let { sound ->
            Tape(sound) { level -> main.post { level(level) } }
        } ?: return null
        this.tape = tape
        val (out, into) = runCatching { ParcelFileDescriptor.createPipe() }.getOrNull() ?: return null
        passed()
        pipe = out
        tape.play(ParcelFileDescriptor.AutoCloseOutputStream(into))
        // Whatever is said from now on is kept until the service is ready for it.
        hearing?.ready()
        return out
    }

    private fun level(level: Float) {
        val hearing = hearing
        val tape = tape ?: return
        hearing?.loud(level)
        if (!works && listener != null && hearing != null && tape.spoken >= STUCK) failed(spoken, hearing, Deaf.Other)
    }

    /** The service has its own copy of the pipe now, or needs none any more. As long as ours is open, nobody hears that the service is gone. */
    private fun passed() {
        pipe?.close()
        pipe = null
    }

    private fun unroll() {
        tape?.drop()
        tape = null
    }

    private fun order(language: String?, long: Boolean, sound: ParcelFileDescriptor?) = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
        putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, context.packageName)
        putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
        putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
        putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, BREAK)
        if (language != null) putExtra(RecognizerIntent.EXTRA_LANGUAGE, language)
        if (Build.VERSION.SDK_INT >= 33) {
            putExtra(RecognizerIntent.EXTRA_ENABLE_FORMATTING, RecognizerIntent.FORMATTING_OPTIMIZE_QUALITY)
            if (sound != null) {
                putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, sound)
                putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, 1)
                putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
                putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, RATE)
            }
            // With our own sound it is over when that ends, and that is when the person says so.
            if (long) putExtra(
                RecognizerIntent.EXTRA_SEGMENTED_SESSION,
                if (sound != null) RecognizerIntent.EXTRA_AUDIO_SOURCE else RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS,
            )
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
            shut()
            return hearing.over(says)
        }
        way++
        shut()
        Log.i("NodeDesk", "Speech: way $way did not work ($why), the next one is tried.")
        begin(language, hearing)
    }

    override val more get() = tape?.more == true

    override fun finish() {
        hush.moment()
        // The service gets the rest and then hears that there is no more.
        tape?.finish() ?: ears?.stopListening()
    }

    override fun drop() {
        if (ears != null) hush.moment()
        unroll()
        hearing = null
        shut()
    }

    /** What the service has understood shows that it gets the sound. */
    private fun understood() {
        works = true
        tape?.trust()
    }

    private fun shut() {
        listener = null
        again = false
        passed()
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
            if (!counts) return
            passed()
            hearing.ready()
        }

        override fun onRmsChanged(rmsdB: Float) {
            // Our own sound says it better.
            if (counts && tape == null) hearing.loud((rmsdB - LOW) / (HIGH - LOW))
        }

        override fun onPartialResults(partialResults: Bundle?) {
            val text = text(partialResults)
            if (!counts || text.isBlank()) return
            understood()
            hearing.partly(text)
        }

        override fun onSegmentResults(segmentResults: Bundle) {
            if (!counts) return
            val text = text(segmentResults)
            if (text.isNotBlank()) understood()
            hearing.certain(text)
        }

        override fun onEndOfSegmentedSession() {
            if (counts) ended()
        }

        /** Without a word: either nobody has spoken, or this service does not get our sound. */
        private fun ended() = if (!works && (tape?.spoken ?: 0) >= DEAF) failed(language, hearing, Deaf.Other) else over(null)

        private fun over(why: Deaf?) {
            again = true
            hearing.over(why)
        }

        override fun onResults(results: Bundle?) {
            if (!counts) return
            val text = text(results)
            if (text.isNotBlank()) understood()
            hearing.certain(text)
            if (counts) ended()
        }

        override fun onError(error: Int) {
            if (!counts) return
            Log.i("NodeDesk", "Speech ended with $error.")
            when (val why = deaf(error)) {
                // It has listened, so this way works.
                Deaf.Quiet -> ended()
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
