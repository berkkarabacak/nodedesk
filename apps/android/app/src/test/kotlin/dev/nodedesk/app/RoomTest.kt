package dev.nodedesk.app

import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RoomTest {
    private fun room(width: Int, height: Int, letters: Float = 1f) = room(width.dp, height.dp, letters)

    @Test
    fun everyWindowHasItsKind() {
        val kinds = mapOf(
            "a small phone" to (room(360, 740) to (Width.Compact to false)),
            "a large phone" to (room(443, 986) to (Width.Compact to false)),
            "it lies: wide, but there is no height for two of anything" to (room(986, 443) to (Width.Expanded to true)),
            "a small phone lies" to (room(740, 360) to (Width.Medium to true)),
            "half of a screen" to (room(443, 420) to (Width.Compact to true)),
            "a small tablet" to (room(673, 841) to (Width.Medium to false)),
            "a large one" to (room(1280, 800) to (Width.Expanded to false)),
        )
        for ((what, case) in kinds) assertEquals(what, case.second, case.first.width to case.first.low)
    }

    @Test
    fun theLimitsBelongToTheLargerSide() {
        assertEquals(listOf(Width.Compact, Width.Medium, Width.Medium, Width.Expanded), listOf(599, 600, 839, 840).map { room(it, 900).width })
        assertEquals(listOf(true, false), listOf(479, 480).map { room(400, it).low })
        assertEquals(listOf(16.dp, 24.dp, 32.dp), listOf(400, 700, 900).map { room(it, 900).edge })
    }

    @Test
    fun onlyPhonesTurnThePictureForAnApp() = assertEquals(listOf(true, true, false, false), listOf(360, 599, 600, 1280).map(::turns))

    @Test
    fun largeLettersNeedMoreRoom() {
        assertFalse(room(400, 800, 1.15f).large)
        assertTrue(room(400, 800, 1.3f).large)
        assertFalse(room(400, 800, 1.3f).huge)
        assertTrue(room(400, 800, 2f).huge)
        assertEquals("the letters do not change the window", Width.Compact, room(400, 800, 2f).width)
    }
}
