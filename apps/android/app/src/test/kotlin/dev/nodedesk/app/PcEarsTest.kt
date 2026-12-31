package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class PcEarsTest {
    /** Speaks all the time, until somebody closes it. */
    private class Voices(private val most: Int = Int.MAX_VALUE) : Sound {
        val closed = CountDownLatch(1)
        private var count = 0
        override fun read(piece: ByteArray): Boolean {
            Thread.sleep(1)
            piece.fill(7)
            return ++count <= most
        }

        override fun close() = closed.countDown()
    }

    /** What the PC gets. */
    private class Pc(val calls: MutableList<String> = CopyOnWriteArrayList()) : Engine by FakeEngine("in") {
        @Volatile var pieces = 0
        @Volatile var takes = true
        override fun dictate(pc: String, turn: Int, language: String) { calls += "$pc $turn $language" }
        override fun say(turn: Int, piece: ByteArray): Boolean {
            pieces++
            return takes
        }

        override fun said(turn: Int) { calls += "said $turn" }
    }

    private class Heard : Hearing {
        val all = CopyOnWriteArrayList<String>()
        override fun ready() { all += "ready" }
        override fun loud(level: Float) {}
        override fun partly(text: String) { all += "? $text" }
        override fun certain(text: String) { all += "! $text" }
        override fun over(why: Deaf?) { all += "over $why" }
    }

    private class Phone(override var there: Boolean = true) : Ears {
        val calls = mutableListOf<String>()
        override fun begin(language: String?, hearing: Hearing) { calls += "begin $language" }
        override fun finish() { calls += "finish" }
        override fun drop() { calls += "drop" }
    }

    private fun until(what: () -> Boolean) {
        val end = System.nanoTime() + 5_000_000_000
        while (!what()) {
            assertTrue("it never came", System.nanoTime() < end)
            Thread.sleep(2)
        }
    }

    private val pc = Pc()
    private var sound = Voices()
    private var hears = true
    private val ears = PcEars(pc, { sound.takeIf { hears } }) { it() }
    private val heard = Heard()
    private fun says(turn: Int, text: String = "", sure: Boolean = false, end: Boolean = false) = ears.heard(Event.Speech(turn, text, sure, end))

    @Test
    fun thePcGetsEverythingFromTheFirstTapToTheSecond() {
        assertFalse(ears.there)
        ears.reaches("a", listOf("en", "it"))
        assertTrue(ears.there && ears.knows("en-US") && ears.knows("it") && !ears.knows("de-DE"))
        ears.begin("en-GB", heard)
        assertEquals(listOf("a 1 en"), pc.calls)
        until { pc.pieces > 3 }
        says(1)
        says(1, "Good mor")
        says(1, "Good morning.", sure = true)
        says(2, "from another time", sure = true)
        ears.finish()
        val before = pc.pieces
        assertTrue(sound.closed.await(5, TimeUnit.SECONDS))
        assertTrue("the last word is often still being said", pc.pieces > before)
        until { pc.calls.last() == "said 1" }
        says(1, "How are you?", sure = true)
        says(1, end = true)
        assertEquals(listOf("ready", "? ", "? Good mor", "! Good morning.", "! How are you?", "over null"), heard.all)
    }

    @Test
    fun nothingComesAfterItWasDropped() {
        ears.reaches("a", listOf("en"))
        ears.begin("en", heard)
        ears.drop()
        assertTrue("nobody is heard any more", sound.closed.await(5, TimeUnit.SECONDS))
        says(1, "late", sure = true)
        says(1, end = true)
        assertEquals(listOf("ready"), heard.all)
        // Whoever goes to another PC is not heard on the one before.
        sound = Voices()
        ears.begin("en", heard)
        ears.reaches("b", listOf("en"))
        assertTrue(sound.closed.await(5, TimeUnit.SECONDS))
    }

    @Test
    fun itSaysWhenItCannot() {
        ears.reaches("a", listOf("en"))
        ears.begin("de", heard)
        hears = false
        ears.begin("en", heard)
        hears = true
        ears.begin("en", heard)
        says(1, end = true)
        assertEquals(listOf("over Unable", "over Other", "ready", "over Other"), heard.all)
        // The microphone breaks off, or the connection does.
        heard.all.clear()
        sound = Voices(most = 3)
        ears.begin("en", heard)
        until { heard.all.last() == "over Other" }
        heard.all.clear()
        sound = Voices()
        pc.takes = false
        ears.begin("en", heard)
        until { heard.all.last() == "over Other" }
    }

    @Test
    fun thePersonChoosesAndTheOtherWayHelpsOut() {
        val phone = Phone()
        var wants = Writes.Pc
        val both = BothEars(phone, ears) { wants }
        // An older PC knows nothing about it.
        both.begin("en", heard)
        assertEquals(listOf("begin en"), phone.calls)
        both.reaches("a", listOf("en"))
        both.begin("en", heard)
        assertEquals(listOf("begin en", "drop"), phone.calls)
        assertEquals(1, pc.calls.size)
        assertEquals(6_000L, both.patience)
        both.drop()
        phone.calls.clear()
        both.begin("tr-TR", heard)
        assertEquals(listOf("begin tr-TR"), phone.calls)
        wants = Writes.Phone
        both.begin("en", heard)
        assertEquals("begin en", phone.calls.last())
        assertEquals(LAST_WORDS, both.patience)
        // A phone without a service has only one way.
        phone.there = false
        assertTrue(both.there)
        both.begin("en", heard)
        assertTrue(pc.calls.any { it == "a 2 en" })
    }

    @Test
    fun thePhoneGoesOnWhenThePcFails() {
        val phone = Phone()
        val both = BothEars(phone, ears) { Writes.Pc }
        both.reaches("a", listOf("en"))
        both.begin("en", heard)
        both.heard(Event.Speech(1, "Good", sure = false, end = false))
        both.heard(Event.Speech(1, "", sure = false, end = true))
        assertEquals("begin en", phone.calls.last())
        assertEquals("nobody hears of it", listOf("ready", "? Good", "! "), heard.all)
        // It is not tried again until the PC is there anew.
        both.begin("en", heard)
        assertEquals(1, pc.calls.count { it.startsWith("a ") })
        both.reaches("a", listOf("en"))
        both.begin("en", heard)
        assertEquals(2, pc.calls.count { it.startsWith("a ") })
        both.drop()
    }
}
