package dev.nodedesk.app

import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale

// The person speaks, the phone or NodeDesk on the PC turns that into text, and the text is typed on the PC.

/** Why the phone has stopped to listen. */
enum class Deaf {
    /** Nobody has said anything that it understood. */
    Quiet,

    /** The phone cannot reach what turns speech into text. */
    Network,

    /** Android does not let it hear. */
    Refused,

    /** This phone cannot do it, or not in this language. */
    Unable,
    Other,
}

/** What the phone says while it listens. All of it on the main thread. */
interface Hearing {
    /** From now on nothing is lost. */
    fun ready()

    /** How loud it is, from 0 to 1. */
    fun loud(level: Float)

    /** What it has understood so far. That can still change. */
    fun partly(text: String)

    /** This is certain. More can come. */
    fun certain(text: String)

    /** It does not listen any more. `null` if that was the end of a sentence. */
    fun over(why: Deaf?)
}

/** What turns speech into text. */
interface Ears {
    /** There is something that can do it. */
    val there: Boolean

    /** Listens until [Hearing.over]. [language]: such as `en-US`, or `null` for the one of the phone. */
    fun begin(language: String?, hearing: Hearing)

    /** What was said until now still counts. After that comes [Hearing.over]. */
    fun finish()

    /** Stops at once. Nothing more comes. */
    fun drop()

    /** Between two times of listening: something was said that has to be listened to first. */
    val more: Boolean get() = false

    /** So long the last words may need after [finish], in milliseconds. */
    val patience: Long get() = LAST_WORDS

    /** The person looks at this PC now. It can turn speech in these [languages] into text itself, see [PcEars]. */
    fun reaches(pc: String, languages: List<String>) {}

    /** What the PC says about it. */
    fun heard(event: Event.Speech) {}
}

/** For a phone that cannot do it. */
object NoEars : Ears {
    override val there = false
    override fun begin(language: String?, hearing: Hearing) = hearing.over(Deaf.Unable)
    override fun finish() {}
    override fun drop() {}
}

/** It goes off by itself after so many milliseconds without a word. Nobody should be heard who has forgotten it. */
const val FORGOTTEN = 600_000L

/** So long the last words may need after the person has stopped. */
const val LAST_WORDS = 3_000L

/** So often it may fail in a row, and how long it waits before it tries again. */
const val FAILS = 4
const val AGAIN_AFTER = 400L

/** Listens until the person stops it. A phone by itself only listens to one sentence, so it may have to begin again: nobody should notice. */
class Talk(private val ears: Ears, private val clock: Clock) {
    /** Types this on the PC. */
    var type: (String) -> Unit = {}

    /** It is off now. The sentence says why, if the person did not want that. */
    var ended: (Int?) -> Unit = {}

    /** The person wants to speak. */
    var on by mutableStateOf(false)
        private set

    /** The phone listens. What is said before is lost. */
    var ready by mutableStateOf(false)
        private set

    /** What was said and is not typed yet. */
    var words by mutableStateOf("")
        private set

    /** From 0 to 1. */
    var loud by mutableFloatStateOf(0f)
        private set

    /** The person has stopped, and only the last words are missing. */
    private var stopping = false

    /** One sentence is over, and the next time has not begun. */
    private var between = false

    val there get() = ears.there

    /** See [Ears.reaches]. */
    fun reaches(pc: String, languages: List<String>) = ears.reaches(pc, languages)
    fun heard(event: Event.Speech) = ears.heard(event)
    private var language: String? = null
    private var fails = 0
    private var heardAt = 0L

    /** Counts how often it began to listen. What comes from an earlier time does not count. */
    private var turn = 0
    private var later: () -> Unit = {}

    /** Nobody may be heard who has forgotten that the phone listens. */
    private var watch: () -> Unit = {}

    fun begin(language: String?) {
        if (on) return
        this.language = language
        on = true
        stopping = false
        fails = 0
        heardAt = clock.now
        remember()
        listen()
    }

    private fun remember() {
        val left = FORGOTTEN - (clock.now - heardAt)
        if (left <= 0) return end(R.string.notice_talk_forgotten)
        watch = clock.later(left) { if (on) remember() }
    }

    /** What was said until now is still typed. */
    fun stop() {
        if (!on || stopping) return
        if (!ready || between && !ears.more) return end(null)
        stopping = true
        val again = later
        val last = clock.later(ears.patience) { end(null) }
        later = { again(); last() }
        ears.finish()
    }

    /** Nobody can see it any more, or there is no PC that could get the text. */
    fun drop() {
        if (!on) return
        words = ""
        end(null)
    }

    /** From now on the person speaks another language. */
    fun speaks(language: String?) {
        if (language == this.language) return
        this.language = language
        if (!on || stopping) return
        pass(words)
        quiet()
        listen()
    }

    private fun listen() {
        between = false
        val mine = ++turn
        ears.begin(language, object : Hearing {
            private val counts get() = on && turn == mine
            override fun ready() {
                if (counts) ready = true
            }

            override fun loud(level: Float) {
                if (counts) loud = level.coerceIn(0f, 1f)
            }

            override fun partly(text: String) {
                if (!counts || text.isBlank()) return
                heard()
                words = text.trim()
            }

            override fun certain(text: String) {
                if (!counts) return
                if (text.isNotBlank()) heard()
                // Some services say the whole sentence as something that can change, and then end with nothing.
                pass(text.ifBlank { words })
            }

            override fun over(why: Deaf?) {
                if (counts) over(mine, why)
            }
        })
    }

    private fun heard() {
        fails = 0
        heardAt = clock.now
    }

    /** A space follows, so that the next sentence does not stick to it. */
    private fun pass(text: String) {
        words = ""
        if (text.isNotBlank()) type(text.trim() + " ")
    }

    private fun over(mine: Int, why: Deaf?) {
        // It never became certain, but the person has seen it and expects it.
        pass(words)
        if (stopping) return end(null)
        when (why) {
            Deaf.Refused -> return end(R.string.notice_talk_refused)
            Deaf.Unable -> return end(R.string.notice_no_speech)
            else -> {}
        }
        val failed = why == Deaf.Network || why == Deaf.Other
        if (failed && ++fails >= FAILS) return end(if (why == Deaf.Network) R.string.notice_talk_network else R.string.notice_talk_failed)
        // Never at once: some phones end it before they have begun, and that would go round and round.
        between = true
        if (failed) {
            ready = false
            loud = 0f
        }
        later = clock.later(if (failed) AGAIN_AFTER * fails else SHORT) { if (on && turn == mine) listen() }
    }

    private fun quiet() {
        later()
        later = {}
        between = false
        turn++
        ears.drop()
        ready = false
        loud = 0f
    }

    private fun end(@StringRes why: Int?) {
        val last = words
        on = false
        stopping = false
        watch()
        watch = {}
        quiet()
        pass(last)
        ended(why)
    }

    private companion object {
        const val SHORT = 50L
    }
}

/** The languages that the person has chosen in Android, without those that differ only in the country. */
fun tongues(all: List<Locale>): List<Locale> = all.filter { it.language.isNotEmpty() }.distinctBy { it.language }

/** The one after [now], or the first one. */
fun List<Locale>.after(now: Locale): Locale = this[(indexOf(now) + 1) % size]
