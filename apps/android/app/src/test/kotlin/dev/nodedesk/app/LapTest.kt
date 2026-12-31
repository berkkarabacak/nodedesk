package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LapTest {
    @Test
    fun aHalfOpenPhoneHasThePictureAboveTheFold() {
        assertEquals("a large one that lies", Lap(920, 0), lap(920, 920, 1840, 2.625f))
        assertEquals("the fold itself takes some room", Lap(940, 40), lap(900, 940, 1840, 2.625f))
        assertEquals("a small one that stands", Lap(1320, 0), lap(1320, 1320, 2640, 3f))
    }

    @Test
    fun withoutRoomOnBothSidesThePageStaysAsItIs() {
        assertEquals("nothing of the picture could be seen", FLAT, lap(300, 300, 1840, 2.625f))
        assertEquals("the keys would not fit", FLAT, lap(1300, 1300, 1840, 2.625f))
        assertEquals(false, FLAT.on)
    }

    @Test
    fun theKeysAlwaysLeaveRoomForTheTouchpad() {
        for (high in 240..700) {
            val keys = lapRow(high.toFloat()) * (LETTER_ROWS + 1) + UNDER
            assertTrue("$high: $keys", high - keys >= 90)
        }
        assertEquals("not larger than on other phones", 46f, lapRow(700f), 0f)
    }
}
