package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlinx.coroutines.runBlocking

class FieldsTest {
    private val fields = Fields()
    private val area = Area(1, 2, 3, 4)

    private fun tap(now: Long) {
        fields.touched()
        fields.tapped(now)
    }

    @Test
    fun theKeyboardOpensWhenNoSecondTapCanFollow() {
        tap(1000)
        assertEquals("the PC was fast", 200L, fields.answer(1100, area))
        assertFalse(fields.due(1299))
        assertTrue(fields.due(1300))
        assertFalse("only once", fields.due(1301))
        assertEquals("the field stays known for the picture", area, fields.area)
    }

    @Test
    fun aSlowAnswerOpensItAtOnceAndAVerySlowOneNever() {
        for ((wait, opens) in listOf(301 to true, 2_499 to true, 2_500 to true, 2_501 to false, 60_000 to false)) {
            tap(1000)
            assertEquals("$wait", if (opens) 0L else null, fields.answer(1000L + wait, null))
            assertEquals("$wait", opens, fields.due(1000L + wait))
        }
    }

    @Test
    fun aBusyPhoneDoesNotOpenItTooLateEither() {
        for ((asked, opens) in listOf(2_500 to true, 2_501 to false)) {
            tap(1000)
            fields.answer(1200, area)
            assertEquals("$asked", opens, fields.due(1000L + asked))
        }
    }

    @Test
    fun anotherTouchMeansSomethingElse() {
        tap(1000)
        fields.touched()
        assertNull("before the answer", fields.answer(1100, area))
        assertFalse(fields.due(1400))
        tap(2000)
        fields.answer(2100, area)
        fields.touched()
        assertFalse("after the answer", fields.due(2400))
        fields.tapped(2450) // The second tap of two hits the same field.
        assertEquals(250L, fields.answer(2500, area))
        assertTrue(fields.due(2750))
    }

    @Test
    fun whoClosesTheKeyboardHasToTapAgain() {
        tap(1000)
        fields.answer(1100, area)
        fields.forget()
        assertNull(fields.area)
        assertFalse(fields.due(1400))
        assertNull("another answer to the same tap", fields.answer(1500, area))
        tap(3000)
        assertEquals(200L, fields.answer(3100, area))
        assertTrue(fields.due(3300))
    }

    /** A keyboard that needs so many milliseconds from a request. An earlier one does not count if `loses` says so. */
    private class Slow(private val needs: Long, private val loses: Boolean) {
        var now = 0L
        private var asked = listOf(0L)
        val asks get() = asked.size
        fun there() = asked.any { (!loses || it == asked.last()) && now - it >= needs }
        fun ask() {
            asked += now
        }
    }

    @Test
    fun aSlowKeyboardIsAskedAgainAndNotTakenBack() {
        fun wait(needs: Long, loses: Boolean) = Slow(needs, loses).let { it to runBlocking { comes(it::there, it::ask) { time -> it.now += time } } }
        for ((needs, asks) in listOf(200L to 1, 1_500L to 1, 1_600L to 2, 3_000L to 2, 4_500L to 2)) {
            val (keyboard, came) = wait(needs, false)
            assertTrue("$needs", came)
            assertEquals("$needs", asks, keyboard.asks)
        }
        assertTrue("the first request got lost", wait(2_900, true).second)
        val (never, came) = wait(1_000_000, false)
        assertFalse("Android does not want it, and the key row does not stay alone", came)
        assertEquals(GIVE_UP, never.now)
    }

    @Test
    fun whoTapsAFieldWhileTheKeyboardClosesGetsItBack() {
        fields.asked(1000)
        assertEquals(200L, fields.opened(1200))
        assertNull("nobody waits any more", fields.opened(1300))
        assertFalse(fields.closing)
        assertEquals("only for a moment, if it is another one that comes", CLOSED, fields.closes(5000))
        assertTrue(fields.closing)
        tap(5100)
        fields.closed()
        assertEquals("the tap was later", 200L, fields.answer(5200, area))
        assertTrue(fields.due(5400))
        fields.asked(5400)
        assertFalse("the page must not close it now", fields.closing)
    }

    @Test
    fun whoClosedTheKeyboardAfterTheTapDoesNotGetItBack() {
        fields.asked(1000)
        fields.opened(1200)
        tap(4900)
        fields.closes(5000)
        fields.closed()
        assertNull(fields.answer(5100, area))
    }

    @Test
    fun theEarlierKeyboardMayCloseAfterTheNextWish() {
        fields.asked(1000)
        assertEquals("the new one is still coming", ASK_AGAIN, fields.closes(1100))
        fields.asked(2000)
        assertEquals("that takes too long", CLOSED, fields.closes(2000 + ASK_AGAIN))
        fields.asked(5000)
        fields.opened(5100)
        assertEquals("the person has closed it quickly", CLOSED, fields.closes(5200))
    }

    @Test
    fun thePictureFollowsTheKeyboardUntilThePersonMovesIt() {
        assertFalse(fields.follows)
        fields.asked(1000)
        assertTrue("the keyboard rises in many steps", fields.follows)
        fields.moved()
        assertFalse("nothing pulls the picture back", fields.follows)
        fields.asked(3000)
        assertTrue("the next field", fields.follows)
    }

    @Test
    fun nothingHappensWithoutATapOrAnAnswer() {
        assertNull(fields.answer(1000, area))
        assertFalse(fields.due(2000))
        tap(3000)
        assertFalse("the tap went somewhere else", fields.due(3400))
        tap(4000)
        fields.answer(4100, area)
        fields.due(4300)
        tap(5000)
        assertNull("the next tap has no field yet", fields.area)
    }
}
