package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PicturesTest {
    @Test
    fun onlyVeryLargePicturesAreMadeSmaller() {
        assertEquals("the whole screen of a phone", 1220 to 2712, within(1220, 2712))
        assertEquals(2000 to 2000, within(2000, 2000))
        assertEquals("a photo", 2309 to 1732, within(4000, 3000))
        assertEquals(1 to 1, within(1, 1))
        for ((width, height) in listOf(12_000 to 9_000, 100_000 to 3, 1 to 50_000_000, 65_535 to 65_535)) {
            val (wide, high) = within(width, height)
            assertTrue("$width x $height", wide in 1..width && high in 1..height)
        }
    }
}
