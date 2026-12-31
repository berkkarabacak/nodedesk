package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

private class FakeEars(override var there: Boolean = true) : Ears {
    override var more = false
    val calls = mutableListOf<String>()
    lateinit var hearing: Hearing
    override fun begin(language: String?, hearing: Hearing) {
        calls += "begin $language"
        this.hearing = hearing
    }

    override fun finish() { calls += "finish" }
    override fun drop() { calls += "drop" }
}

class TalkTest {
    private val ears = FakeEars()
    private val clock = FakeClock()
    private val typed = mutableListOf<String>()
    private val ends = mutableListOf<Int?>()
    private val talk = Talk(ears, clock).apply {
        type = { typed += it }
        ended = { ends += it }
    }
    private val begun get() = ears.calls.count { it.startsWith("begin") }

    @Test
    fun whatIsCertainIsTypedAndItListensAgain() {
        talk.begin("en-US")
        assertFalse(talk.ready)
        ears.hearing.ready()
        assertTrue(talk.on && talk.ready)
        ears.hearing.loud(3f)
        assertEquals(1f, talk.loud)
        ears.hearing.partly(" hello wor")
        assertEquals("hello wor", talk.words)
        assertEquals("it can still change", listOf<String>(), typed)
        ears.hearing.certain("Hello world.")
        assertEquals(listOf("Hello world. "), typed)
        assertEquals("", talk.words)
        ears.hearing.over(null)
        assertTrue("nobody notices that it begins anew", talk.on && talk.ready && talk.loud == 1f)
        clock.pass(1000)
        assertTrue(talk.on && talk.ready)
        assertEquals(listOf("begin en-US", "begin en-US"), ears.calls)
        ears.hearing.certain("Again")
        assertEquals(listOf("Hello world. ", "Again "), typed)
        assertTrue(ends.isEmpty())
    }

    @Test
    fun manySentencesWithoutAnEndAreFineToo() {
        talk.begin(null)
        ears.hearing.ready()
        for (text in listOf("One.", "", "  ", "Two.")) ears.hearing.certain(text)
        assertEquals(listOf("One. ", "Two. "), typed)
        assertEquals(1, begun)
    }

    @Test
    fun whatThePersonHasSeenIsNotLost() {
        talk.begin(null)
        ears.hearing.ready()
        ears.hearing.partly("this one")
        ears.hearing.over(Deaf.Quiet)
        assertEquals(listOf("this one "), typed)
        clock.pass(1000)
        ears.hearing.partly("and that")
        ears.hearing.over(Deaf.Network)
        assertEquals(listOf("this one ", "and that "), typed)
    }

    /** The speech service of many phones does this when it gets the sound from us. */
    @Test
    fun anEmptyEndDoesNotThrowTheSentenceAway() {
        talk.begin(null)
        ears.hearing.ready()
        ears.hearing.partly("the whole sentence")
        ears.hearing.certain("")
        assertEquals(listOf("the whole sentence "), typed)
        ears.hearing.over(null)
        assertEquals(listOf("the whole sentence "), typed)
        assertTrue(talk.on)
    }

    @Test
    fun afterStopTheLastWordsStillCome() {
        talk.begin(null)
        ears.hearing.ready()
        ears.hearing.partly("the last")
        talk.stop()
        talk.stop()
        assertEquals(1, ears.calls.count { it == "finish" })
        assertTrue("they are on their way", talk.on)
        ears.hearing.certain("The last words.")
        ears.hearing.over(null)
        assertFalse(talk.on)
        clock.pass(60_000)
        assertEquals(listOf("The last words. "), typed)
        assertEquals("the person wanted it", listOf<Int?>(null), ends)
        assertEquals(1, begun)
    }

    @Test
    fun aPhoneThatNeverAnswersDoesNotKeepThem() {
        talk.begin(null)
        ears.hearing.ready()
        ears.hearing.partly("the last")
        talk.stop()
        clock.pass(LAST_WORDS)
        assertFalse(talk.on)
        assertEquals(listOf("the last "), typed)
        ears.hearing.certain("The last words.")
        assertEquals("too late", listOf("the last "), typed)
    }

    @Test
    fun stopBeforeItListensIsAtOnce() {
        talk.begin(null)
        talk.stop()
        assertFalse(talk.on)
        talk.begin(null)
        ears.hearing.ready()
        ears.hearing.over(null)
        talk.stop()
        assertFalse(talk.on)
        clock.pass(60_000)
        assertEquals("it does not begin again by itself", 2, begun)
    }

    @Test
    fun stopBetweenTwoSentencesStillTypesWhatWasSaid() {
        talk.begin(null)
        ears.hearing.ready()
        ears.hearing.over(null)
        ears.more = true
        talk.stop()
        assertTrue(talk.on)
        clock.pass(100)
        assertEquals("the service gets the rest", 2, begun)
        ears.hearing.certain("The rest.")
        ears.hearing.over(null)
        assertFalse(talk.on)
        assertEquals(listOf("The rest. "), typed)
        clock.pass(60_000)
        assertEquals(2, begun)
    }

    @Test
    fun oneThatNeverEndsIsNotForgottenEither() {
        talk.begin(null)
        ears.hearing.ready()
        clock.pass(FORGOTTEN - 1000)
        ears.hearing.certain("Still here.")
        clock.pass(FORGOTTEN - 1000)
        assertTrue(talk.on)
        clock.pass(1000)
        assertFalse(talk.on)
        assertEquals(listOf<Int?>(R.string.notice_talk_forgotten), ends)
    }

    @Test
    fun droppedMeansThatNothingIsTyped() {
        talk.begin(null)
        ears.hearing.ready()
        ears.hearing.partly("nobody sees that")
        talk.drop()
        assertFalse(talk.on)
        ears.hearing.certain("nobody sees that")
        assertTrue(typed.isEmpty())
        assertEquals("drop", ears.calls.last())
    }

    @Test
    fun aFewFailuresDoNotMatter() {
        talk.begin(null)
        repeat(FAILS - 1) {
            ears.hearing.over(Deaf.Network)
            clock.pass(10_000)
        }
        assertTrue(talk.on)
        ears.hearing.partly("there it is")
        ears.hearing.over(null)
        clock.pass(10_000)
        repeat(FAILS - 1) {
            ears.hearing.over(Deaf.Other)
            clock.pass(10_000)
        }
        assertTrue("it counts anew", talk.on)
        ears.hearing.over(Deaf.Other)
        assertEquals(listOf<Int?>(R.string.notice_talk_failed), ends)
        assertFalse(talk.on)
    }

    @Test
    fun everyEndHasItsSentence() {
        fun end(why: Deaf, times: Int): Int? {
            ends.clear()
            talk.begin(null)
            repeat(times) {
                assertTrue(talk.on)
                ears.hearing.over(why)
                clock.pass(10_000)
            }
            assertFalse(talk.on)
            return ends.single()
        }
        assertEquals(R.string.notice_talk_network, end(Deaf.Network, FAILS))
        assertEquals(R.string.notice_talk_failed, end(Deaf.Other, FAILS))
        assertEquals(R.string.notice_talk_refused, end(Deaf.Refused, 1))
        assertEquals(R.string.notice_no_speech, end(Deaf.Unable, 1))
        assertEquals(R.string.notice_talk_forgotten, end(Deaf.Quiet, 60))
    }

    @Test
    fun anotherLanguageBeginsAnew() {
        talk.begin("en-US")
        ears.hearing.ready()
        ears.hearing.partly("hello")
        val old = ears.hearing
        talk.speaks("tr-TR")
        assertEquals(listOf("begin en-US", "drop", "begin tr-TR"), ears.calls)
        assertEquals("what was said stays", listOf("hello "), typed)
        old.certain("hello")
        old.over(null)
        clock.pass(1000)
        assertEquals(listOf("hello "), typed)
        assertEquals(2, begun)
        talk.speaks("tr-TR")
        assertEquals(2, begun)
    }

    @Test
    fun everyLanguageIsThereOnce() {
        val all = listOf("en-US", "tr-TR", "en-GB", "de-DE").map(Locale::forLanguageTag)
        val three = tongues(all)
        assertEquals(listOf("en-US", "tr-TR", "de-DE"), three.map { it.toLanguageTag() })
        assertEquals("tr", chosen(three, "tr")!!.language)
        assertEquals("the first one of the phone", "en", chosen(three, "")!!.language)
        assertEquals("one that the phone does not have any more", "en", chosen(three, "fr")!!.language)
        assertNull("nothing to choose", chosen(tongues(all.take(1)), "tr"))
        assertEquals(three[1], three.after(three[0]))
        assertEquals(three[0], three.after(three[2]))
    }

    @Test
    fun aLongTextShowsItsEnd() {
        assertEquals("short", lastWords("short"))
        assertEquals("… three four", lastWords("one two three four", 13))
        assertEquals("… oneverylongword", lastWords("xxoneverylongword", 15))
    }

    @Test
    fun theBestServiceComesFirst() {
        val google = "com.google.android.googlequicksearchbox"
        assertEquals(listOf(google, "com.google.android.tts", "com.a", "com.b"), sorted(listOf("com.a", "com.google.android.tts", "com.b", google)) { it })
        assertEquals(listOf("com.a"), sorted(listOf("com.a")) { it })
    }

    // The sound check

    @Test
    fun theCheckSaysWhatIsMissing() {
        assertEquals(Voice.None, voice(can = false, Mic.Off, checks = true))
        assertEquals(Voice.Possible, voice(can = false, Mic.Off, checks = true, cable = true))
        val states = mapOf(Cable.Working to Voice.Working, Cable.Restart to Voice.Restart, Cable.Refused to Voice.Refused, Cable.Failed to Voice.Failed)
        for ((state, says) in states) assertEquals(says, voice(can = false, Mic.Off, checks = true, cable = true, state))
        assertEquals(Voice.Off, voice(can = true, Mic.Off, checks = true, cable = false, Cable.Ready))
        assertEquals(Voice.Off, voice(can = true, Mic.Off, checks = true))
        assertEquals(Voice.Starting, voice(can = true, Mic.Starting, checks = true))
        assertEquals(Voice.Older, voice(can = true, Mic.On, checks = false))
        assertNull(voice(can = true, Mic.On, checks = true))
    }

    private fun Proof.pass(from: Long, time: Long, here: Int, there: Int): Voice =
        (from until from + time step 100).map { next(it, here, there) }.last()

    @Test
    fun theCheckHearsBothEnds() {
        val proof = Proof()
        assertEquals("nobody speaks", Voice.Speak, proof.pass(0, 30_000, here = 20, there = 0))
        assertEquals("it needs a moment", Voice.Speak, proof.pass(30_000, 1000, here = 70, there = 0))
        assertEquals(Voice.Arrives, proof.pass(31_000, 1000, here = 70, there = 60))
        assertEquals("a break between two words", Voice.Arrives, proof.pass(32_000, 3000, here = 10, there = 0))
        assertEquals("and after a while", Voice.Speak, proof.pass(35_000, 5000, here = 10, there = 0))
        assertEquals(Voice.Lost, proof.pass(40_000, 2000, here = 70, there = 0))
        assertEquals("it stays until it arrives", Voice.Lost, proof.pass(42_000, 5000, here = 10, there = 0))
        assertEquals(Voice.Arrives, proof.pass(47_000, 100, here = 10, there = 40))
    }

    @Test
    fun aPhoneThatStoodStillDoesNotCountAsSpeaking() {
        val proof = Proof()
        proof.next(0, 80, 0)
        assertEquals(Voice.Speak, proof.next(60_000, 80, 0))
    }
}
