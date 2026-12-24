package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ViewportTest {
    private val phone = Box(0f, 0f, 1000f, 2000f)
    private fun view(room: Box = phone) = Viewport().apply {
        screen(2000, 1000)
        room(room, room)
        picture(1920, 960)
    }

    @Test
    fun theWholePictureFitsAtFirst() {
        val upright = view()
        assertEquals(listOf(1000f, 500f, 0f, 750f), listOf(upright.width, upright.height, upright.left, upright.top))
        // Beside a camera of 100 pixels.
        val lying = view(Box(100f, 0f, 2000f, 1000f))
        assertEquals(listOf(1900f, 950f, 100f, 25f), listOf(lying.width, lying.height, lying.left, lying.top))
        assertEquals(0.5f, upright.scale, 0.001f)
    }

    @Test
    fun placesMatchInBothDirections() {
        val view = view()
        view.zoom(3f, 200f, 900f)
        for (pc in listOf(0, 1, 30000, EDGE)) {
            assertEquals(pc, view.pcX(view.xOf(pc)))
            assertEquals(pc, view.pcY(view.yOf(pc)))
        }
        assertEquals(0, view.pcX(-5000f))
        assertEquals(EDGE, view.pcY(5000f))
    }

    @Test
    fun zoomKeepsThePlaceUnderTheFingersAndHasLimits() {
        val view = view()
        val x = view.pcX(400f)
        val y = view.pcY(1000f)
        view.zoom(4f, 400f, 1000f)
        assertEquals(400f, view.xOf(x), 0.5f)
        assertEquals(1000f, view.yOf(y), 0.5f)
        view.zoom(100f, 400f, 1000f)
        assertEquals(MAX_ZOOM, view.zoom, 0f)
        view.zoom(0f, 400f, 1000f)
        assertEquals(1f, view.zoom, 0f)
        assertEquals(750f, view.top, 0.01f)
    }

    @Test
    fun aZoomedPictureLeavesNoGapAndReachesEveryEdge() {
        val view = view()
        view.zoom(6f, 500f, 1000f)
        view.pan(99999f, 99999f)
        assertEquals(0f, view.left, 0f)
        assertEquals(0f, view.top, 0f)
        view.pan(-99999f, -99999f)
        assertEquals(1000f, view.xOf(EDGE), 0.5f)
        assertEquals(2000f, view.yOf(EDGE), 0.5f)
        assertFalse(view.pan(-1f, 0f))
        assertTrue(view.pan(1f, 0f))
    }

    @Test
    fun thePlaceBeingTypedAtStaysAboveTheKeyboard() {
        val lying = Box(0f, 0f, 2000f, 1000f)
        val view = Viewport().apply {
            screen(2000, 1000)
            room(lying, lying)
            picture(2000, 1000)
        }
        val open = lying.copy(bottom = 400f)
        view.room(lying, open)
        view.reveal(30000, 60000, 50f)
        assertEquals("the size stays", 1f, view.zoom, 0f)
        assertTrue(view.yOf(60000) <= 350.5f)
        view.room(lying, lying)
        assertEquals("the picture comes back", 0f, view.top, 0f)
    }

    @Test
    fun turningThePhoneKeepsTheMiddle() {
        val view = view()
        view.zoom(5f, 300f, 1000f)
        val before = view.pcX(500f) to view.pcY(1000f)
        val lying = Box(0f, 0f, 2000f, 1000f)
        view.room(lying, lying)
        assertEquals(before.first.toFloat(), view.pcX(1000f).toFloat(), 40f)
        assertEquals(before.second.toFloat(), view.pcY(500f).toFloat(), 40f)
    }

    @Test
    fun anotherQualityKeepsTheZoomAndAnotherScreenDoesNot() {
        val view = view()
        view.zoom(3f, 500f, 1000f)
        view.picture(1280, 640)
        assertEquals(3f, view.zoom, 0f)
        view.picture(1000, 562)
        assertEquals(1f, view.zoom, 0f)
        assertEquals(562f, view.height, 1f)
    }

    @Test
    fun nothingIsStrangeBeforeTheFirstPicture() {
        val view = Viewport()
        assertEquals(0, view.pcX(300f))
        assertEquals(1f, view.scale, 0f)
        assertFalse(view.contains(Point(0f, 0f), 100f))
        view.zoom(2f, 10f, 10f)
        assertEquals(0f, view.xOf(EDGE), 0f)
    }
}
