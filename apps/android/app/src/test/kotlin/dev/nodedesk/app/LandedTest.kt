package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LandedTest {
    private val sent = mutableListOf<Input>()
    private val view = Viewport().apply {
        screen(2000, 1000)
        Box(0f, 0f, 1000f, 2000f).let { room(it, it) }
        picture(2000, 1000)
    }
    private val gestures = Gestures(view, Outbox { sent += it }, 1f, {}, {})
    private val landed = Landed()

    /** All fingers of the phone, as Android tells about them. Only those on the picture count. */
    private fun touch(now: Long, vararg all: Pair<Int, Point>) = gestures.touch(now, all.toMap().filterKeys { it in landed })

    @Test
    fun aFingerTapsWhileAnotherOneRestsOnAButton() {
        val rests = 0 to Point(900f, 1600f)
        val taps = 1 to Point(500f, 1000f)
        // Android says nothing about the first one until the second one is on the picture.
        landed.down(1, onPicture = true)
        touch(1000, rests, taps)
        touch(1030, 0 to Point(905f, 1610f), taps)
        landed.up(1)
        touch(1060, rests)
        val place = Input.Move(view.pcX(500f), view.pcY(1000f))
        assertEquals(listOf(place, Input.Press(Button.Left, true), Input.Press(Button.Left, false)), sent)
    }

    @Test
    fun aFingerOnAButtonNeverJoinsTheOnesOnThePicture() {
        landed.down(0, onPicture = true)
        landed.down(1, onPicture = false)
        assertTrue(0 in landed)
        assertFalse(1 in landed)
        landed.up(0)
        assertTrue("the one on the button is still down", landed.none)
        landed.down(1, onPicture = true)
        landed.down(1, onPicture = false)
        assertTrue("numbers are used again", landed.none)
    }

    private val left = 1
    private val right = 2
    private fun MouseButtons.go(down: Int, inside: Boolean) = change(down, inside, listOf(left, right))

    @Test
    fun aMousePressesAndLetsGo() {
        val mouse = MouseButtons()
        assertEquals(listOf(left to true), mouse.go(left, true))
        assertEquals(emptyList<Any>(), mouse.go(left, true))
        assertEquals("a drag may leave the picture", emptyList<Any>(), mouse.go(left, false))
        assertEquals(listOf(right to true), mouse.go(left or right, true))
        assertEquals("letting go counts everywhere", listOf(left to false, right to false), mouse.go(0, false))
        assertEquals(0, mouse.held)
    }

    @Test
    fun whatIsPressedBesideThePictureStaysNothing() {
        val mouse = MouseButtons()
        assertEquals(emptyList<Any>(), mouse.go(left, false))
        assertEquals("the mouse has moved in", emptyList<Any>(), mouse.go(left, true))
        assertEquals("the other button is a new one", listOf(right to true), mouse.go(left or right, true))
        assertEquals(listOf(right to false), mouse.go(left, true))
        assertEquals(emptyList<Any>(), mouse.go(0, true))
        assertEquals("the next click counts", listOf(left to true), mouse.go(left, true))
    }
}
