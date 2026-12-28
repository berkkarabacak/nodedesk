package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

/** What the page around the picture decides without Android. */
class RemoteTest {
    @Test
    fun theMostImportantSignComesFirst() {
        val notice = Sign.Notice(R.string.notice_copied)
        val slow = Sign.Link(R.string.slow, false)
        fun all(notice: Int?, speed: Speed = Speed.Good, usable: Boolean = true, online: Boolean = true) = signs(notice, usable, online, speed)
        assertEquals(emptyList<Sign>(), all(null))
        assertEquals(listOf(notice, slow), all(R.string.notice_copied, Speed.Slow))
        assertEquals(listOf(Sign.Link(R.string.very_slow, true)), all(null, Speed.VerySlow))
        assertEquals("the reason and not what follows from it", listOf(Sign.Link(R.string.no_internet, true)), all(null, Speed.VerySlow, online = false))
        assertEquals("then the page says it", emptyList<Sign>(), all(null, Speed.VerySlow, usable = false, online = false))
    }

    @Test
    fun theBarComesWithMuchRoomAndGoesWithLittle() {
        assertFalse(standing(false, 119.9f))
        assertTrue(standing(false, 120f))
        assertTrue("small movements change nothing", standing(true, 88f))
        assertFalse(standing(true, 87.9f))
    }

    @Test
    fun asManyButtonsAsFit() {
        val all = FIRST_TOOLS
        fun fitting(width: Float) = fitting(all, emptyList(), width)
        assertEquals("four and the menu", all, fitting(272f))
        assertEquals(all.take(3), fitting(271f))
        assertEquals(all.take(3), fitting(220f))
        assertEquals("the keyboard and the menu are always there", all.take(1), fitting(60f))
        assertEquals("a wide phone does not invent any", all, fitting(900f))
    }

    @Test
    fun theBarHasOnlyWhatThePcCanDo() {
        assertEquals(FIRST_TOOLS, usable(FIRST_TOOLS, helper = true, files = true, microphone = true))
        assertEquals(listOf(Tool.Keyboard, Tool.RightClick, Tool.Mode, Tool.Paste), usable(FIRST_TOOLS, helper = false, files = true, microphone = true))
        val all = Tool.entries.toList()
        assertEquals("nothing is there twice", all - setOf(Tool.Helper, Tool.Files, Tool.Microphone), usable(all, helper = false, files = false, microphone = false).sortedBy(all::indexOf))
    }

    @Test
    fun buttonsMoveOnePlace() {
        val all = FIRST_TOOLS
        assertEquals(listOf(Tool.RightClick, Tool.Keyboard, Tool.Mode, Tool.Helper), all.moved(Tool.RightClick, -1))
        assertEquals(listOf(Tool.Keyboard, Tool.RightClick, Tool.Helper, Tool.Mode), all.moved(Tool.Mode, 1))
        assertEquals("the first and the last one stay", all, all.moved(Tool.Keyboard, -1).moved(Tool.Helper, 1))
        assertEquals(all, all.moved(Tool.Sound, 1))
    }

    @Test
    fun theHelpSaysWhatGesturesDoNow() {
        fun lines(touchpad: Boolean, actions: Map<Gesture, Deed>) = dev.nodedesk.app.lines(touchpad, actions).map { (gesture, does) -> gesture to does.id }
        val touch = lines(false, FIRST)
        assertTrue(R.string.help_hold to R.string.right_click in touch)
        assertTrue(R.string.gesture_left to R.string.act_next in touch && R.string.gesture_right to R.string.act_previous in touch)
        assertFalse("scrolling is said once", touch.any { it.first == R.string.gesture_two_left })
        assertFalse("what does nothing is not said", touch.any { it.first == R.string.gesture_down })
        val own = lines(true, FIRST + mapOf(Gesture.TwoTap to Action.Paste, Gesture.Right to Action.Copy, Gesture.Hold to Action.Nothing))
        assertTrue(R.string.gesture_two to R.string.act_paste in own)
        assertTrue(own.none { it.first in listOf(R.string.help_hold, R.string.gesture_hold, R.string.help_sideways, R.string.help_hold_drag) })
        assertTrue(R.string.gesture_left to R.string.act_next in own && R.string.gesture_right to R.string.act_copy in own)
        val both = lines(true, FIRST + mapOf(Gesture.Left to Action.LastWindow, Gesture.Right to Action.LastWindow, Gesture.TwoRight to Action.Copy))
        assertTrue(R.string.help_sideways to R.string.act_last in both && R.string.gesture_two_right to R.string.act_copy in both)
        val mine = dev.nodedesk.app.lines(true, FIRST + (Gesture.Up to Mine(1, "Notes", emptySet(), 'K'.code))).single { it.first == R.string.gesture_up }.second
        assertEquals("with its name", listOf("Notes"), mine.about.toList())
    }

    @Test
    fun numbersHaveNoZerosAtTheEnd() {
        val before = Locale.getDefault()
        try {
            for (language in listOf("en", "de", "ar-EG-u-nu-arab", "fa")) {
                Locale.setDefault(Locale.forLanguageTag(language))
                assertEquals(language, listOf("0.5", "1", "1.25", "0.4", "10"), listOf(0.5f, 1f, 1.25f, 0.4f, 10f).map(::number))
            }
        } finally {
            Locale.setDefault(before)
        }
    }
}
