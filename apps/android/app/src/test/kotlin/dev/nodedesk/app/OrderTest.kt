package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class OrderTest {
    private val all = listOf(Tool.Keyboard, Tool.RightClick, Tool.Mode, Tool.Helper, Tool.Sound)
    private var chosen = all.take(4)
    private val order = Order(chosen, all)

    /** Taps the arrow of the row that is at this place now. */
    private fun arrow(place: Int, by: Int, now: Long) {
        chosen = order.move(order.rows[place], by, chosen, now)
    }

    private fun tick(place: Int, now: Long = 9000) {
        val tool = order.rows[place]
        chosen = order.turn(tool, tool !in chosen, chosen, now)
    }

    @Test
    fun upTappedTwiceAtTheSamePlaceGoesUpTwice() {
        arrow(3, -1, 1000)
        assertEquals(listOf(Tool.Keyboard, Tool.RightClick, Tool.Helper, Tool.Mode), chosen)
        arrow(3, -1, 1300)
        assertEquals(listOf(Tool.Keyboard, Tool.Helper, Tool.RightClick, Tool.Mode), chosen)
        arrow(3, -1, 1600)
        assertEquals(listOf(Tool.Helper, Tool.Keyboard, Tool.RightClick, Tool.Mode), chosen)
        val top = chosen
        arrow(3, -1, 1900)
        assertEquals("it is at the top, and nothing else moves", top, chosen)
        arrow(3, -1, 2200)
        assertEquals(top, chosen)
    }

    @Test
    fun downDoesTheSame() {
        arrow(0, 1, 1000)
        arrow(0, 1, 1300)
        assertEquals(listOf(Tool.RightClick, Tool.Mode, Tool.Keyboard, Tool.Helper), chosen)
    }

    @Test
    fun afterAWhileTheOtherRowIsMeant() {
        arrow(3, -1, 1000)
        assertEquals(Tool.Helper, order.moved)
        order.settle()
        assertNull("the mark is gone", order.moved)
        arrow(3, -1, 1600)
        assertEquals("Mode is there now", all.take(4), chosen)
    }

    @Test
    fun anotherArrowOrAnotherRowIsANewWish() {
        arrow(3, -1, 1000)
        arrow(3, 1, 1300)
        assertEquals("the last one cannot go down", listOf(Tool.Keyboard, Tool.RightClick, Tool.Helper, Tool.Mode), chosen)
        arrow(1, -1, 1400)
        assertEquals(listOf(Tool.RightClick, Tool.Keyboard, Tool.Helper, Tool.Mode), chosen)
    }

    @Test
    fun aRowStaysWhereItIsWhenItIsTurnedOffAndOn() {
        tick(1)
        assertEquals(listOf(Tool.Keyboard, Tool.Mode, Tool.Helper), chosen)
        assertEquals("nothing moves", all, order.rows)
        tick(1)
        assertEquals("the second tap takes it back", all.take(4), chosen)
        tick(4)
        assertEquals(all, chosen)
    }

    @Test
    fun arrowsSkipWhatIsTurnedOff() {
        tick(1)
        arrow(2, -1, 1000)
        assertEquals(listOf(Tool.Mode, Tool.Keyboard, Tool.Helper), chosen)
        assertEquals(listOf(Tool.Mode, Tool.Keyboard, Tool.RightClick, Tool.Helper, Tool.Sound), order.rows)
    }

    /** The whole row of one that is off turns it on, also where the arrows of the others are. */
    @Test
    fun theSecondTapDoesNotTurnOnWhatCameUnderTheFinger() {
        tick(2)
        tick(1)
        arrow(3, -1, 1000)
        assertEquals(listOf(Tool.Helper, Tool.Keyboard), chosen)
        assertEquals(Tool.Mode, order.rows[3])
        tick(3, 1300)
        assertEquals("it means Helper, which is at the top", listOf(Tool.Helper, Tool.Keyboard), chosen)
        tick(3, 2000)
        assertEquals(listOf(Tool.Helper, Tool.Keyboard, Tool.Mode), chosen)
    }

    @Test
    fun theNextTimeTheChosenOnesAreAtTheTop() {
        assertEquals(listOf(Tool.Sound, Tool.Mode, Tool.Keyboard, Tool.RightClick, Tool.Helper), Order(listOf(Tool.Sound, Tool.Mode), all).rows)
    }
}
