package dev.nodedesk.app

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale
import kotlin.concurrent.thread

/** What turns speech into text when the person wants to speak: NodeDesk on the PC, or the service of the phone. */
enum class Writes { Pc, Phone }

/** The phone listens for so many milliseconds after the person has stopped. People tap a bit too early. */
private const val TAIL = 200L

/**
 * NodeDesk on the PC turns the speech into text. The phone takes it up from the first tap to the second and sends it there
 * over the connection that it has anyway, and nowhere else. [post] runs something on the main thread. [open] opens the
 * microphone.
 */
class PcEars(private val engine: Engine, private val open: () -> Sound?, private val post: (() -> Unit) -> Unit) : Ears {
    private var pc = ""

    /** What the PC in front knows, with two letters each. */
    private var languages by mutableStateOf(emptyList<String>())
    private var turn = 0
    private var now: Run? = null

    override val there get() = languages.isNotEmpty()
    override val patience get() = 6_000L

    /** `null` is the language of the phone. */
    fun knows(language: String?) = short(language) in languages

    override fun reaches(pc: String, languages: List<String>) {
        if (pc != this.pc) drop()
        this.pc = pc
        this.languages = languages
    }

    override fun begin(language: String?, hearing: Hearing) {
        drop()
        if (!knows(language)) return hearing.over(Deaf.Unable)
        val sound = open() ?: return hearing.over(Deaf.Other)
        val mine = Run(++turn, sound, hearing)
        now = mine
        engine.dictate(pc, turn, short(language))
        // Nothing is lost from now on, also while the PC still gets ready.
        hearing.ready()
        mine.start()
    }

    override fun finish() {
        now?.ends(TAIL)
    }

    override fun drop() {
        now?.ends(0)
        now = null
    }

    override fun heard(event: Event.Speech) {
        val now = now?.takeIf { it.turn == event.turn } ?: return
        when {
            event.end -> {
                this.now = null
                val asked = now.asked
                now.ends(0)
                now.hearing.over(if (asked) null else Deaf.Other)
            }
            event.sure -> now.hearing.certain(event.text)
            else -> now.hearing.partly(event.text)
        }
    }

    private inner class Run(val turn: Int, private val sound: Sound, val hearing: Hearing) {
        @Volatile private var until = Long.MAX_VALUE
        val asked get() = until != Long.MAX_VALUE

        fun ends(after: Long) {
            until = minOf(until, System.nanoTime() / 1_000_000 + after)
        }

        fun start() = thread(name = "speech to the PC") {
            val piece = ByteArray(PIECE_BYTES)
            // It ends when the PC does not take anything more, too. Then the PC says so, or the connection is over.
            while (System.nanoTime() / 1_000_000 < until && sound.read(piece) && engine.say(turn, piece)) {
                val level = loudness(piece)
                post { if (now === this) hearing.loud(level) }
            }
            sound.close()
            engine.said(turn)
            // Without a microphone nobody can speak, so the person should not go on.
            if (!asked) post { heard(Event.Speech(turn, "", sure = false, end = true)) }
        }
    }

    private fun short(language: String?) = (language?.let(Locale::forLanguageTag) ?: Locale.getDefault()).language
}

/**
 * Both ways to turn speech into text. [wants] is what the person has chosen. The other way helps out if that one does not
 * know the language, is not there, or has failed on this PC.
 */
class BothEars(private val phone: Ears, private val pc: PcEars, private val wants: () -> Writes) : Ears {
    private var now: Ears = phone

    /** The PC could not do it, so it is not asked again until the next connection. */
    private var failed = false

    override val there get() = phone.there || pc.there
    override val more get() = now.more
    override val patience get() = now.patience

    override fun reaches(pc: String, languages: List<String>) {
        failed = false
        this.pc.reaches(pc, languages)
    }

    override fun heard(event: Event.Speech) = pc.heard(event)

    override fun begin(language: String?, hearing: Hearing) {
        val able = pc.knows(language) && !failed
        if (!able || wants() == Writes.Phone && phone.there) return switch(phone).begin(language, hearing)
        switch(pc).begin(language, object : Hearing by hearing {
            override fun over(why: Deaf?) {
                if (why == null || !phone.there) return hearing.over(why)
                failed = true
                // What was understood until now stays, and the phone goes on from here.
                hearing.certain("")
                switch(phone).begin(language, hearing)
            }
        })
    }

    private fun switch(next: Ears): Ears {
        if (next !== now) now.drop()
        now = next
        return next
    }

    override fun finish() = now.finish()
    override fun drop() = now.drop()
}
