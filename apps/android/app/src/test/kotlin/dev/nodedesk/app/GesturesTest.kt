package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private val DOWN = Input.Press(Button.Left, true)
private val UP = Input.Press(Button.Left, false)
private val RIGHT_CLICK = listOf(Input.Press(Button.Right, true), Input.Press(Button.Right, false))

/**
 * A phone of 1000 by 2000 pixels with one pixel per dp. The PC has 2000 by 1000
 * pixels, so its picture is half as large and starts 750 pixels from the top.
 */
class GesturesTest {
    private val sent = mutableListOf<Input>()
    private var now = 10_000L
    private var buzzed = 0
    private val sentAt = mutableListOf<Long>()
    private val view = Viewport().apply {
        screen(2000, 1000)
        Box(0f, 0f, 1000f, 2000f).let { room(it, it) }
        picture(2000, 1000)
    }
    private val gestures = Gestures(view, Outbox { sent += it; sentAt += now }, 1f, 400, { buzzed++ }, {})
    private val fingers = linkedMapOf<Int, Point>()

    private fun at(x: Int, y: Int) = Point(x.toFloat(), y.toFloat())
    private fun pass(time: Int) = repeat(time) { now++; if (now % 16 == 0L) gestures.tick(now) }
    private fun touch() = gestures.touch(now, fingers.toMap())

    private fun down(x: Int, y: Int, finger: Int = 0) {
        fingers[finger] = at(x, y)
        touch()
    }

    private fun up(finger: Int = 0) {
        fingers.remove(finger)
        touch()
    }

    /** Moves the finger evenly, with an event every 8 milliseconds. */
    private fun slide(toX: Int, toY: Int, time: Int, finger: Int = 0) {
        val from = fingers.getValue(finger)
        val steps = time / 8
        for (n in 1..steps) {
            pass(8)
            fingers[finger] = from + (at(toX, toY) - from) * (n.toFloat() / steps)
            touch()
        }
    }

    private fun tap(x: Int, y: Int) {
        down(x, y)
        pass(60)
        up()
    }

    private fun took(): List<Input> = sent.toList().also { sent.clear(); sentAt.clear() }
    private fun place(x: Int, y: Int) = Input.Move(view.pcX(x.toFloat()), view.pcY(y.toFloat()))
    private val List<Input>.wheel get() = filterIsInstance<Input.Wheel>()

    @Test
    fun aTapClicksWhereItTouches() {
        tap(250, 875)
        assertEquals(listOf(Input.Move(16384, 16384), DOWN), took())
        pass(300)
        assertEquals("the button comes up when no drag follows", listOf(UP), took())
    }

    @Test
    fun twoTapsAreADoubleClickInExactlyTheSamePlace() {
        tap(250, 875)
        pass(120)
        tap(258, 869)
        assertEquals(listOf(place(250, 875), DOWN, UP, DOWN, UP), took())
        pass(500)
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun slowAndTripleTapsStayInTheSamePlaceToo() {
        repeat(3) {
            tap(250 + it * 5, 875)
            pass(300)
        }
        assertEquals(List(3) { listOf(place(250, 875), DOWN, UP) }.flatten(), took())
    }

    @Test
    fun aTapElsewhereIsAClickElsewhere() {
        tap(250, 875)
        pass(100)
        tap(320, 875)
        pass(300)
        assertEquals(listOf(place(250, 875), DOWN, UP, place(320, 875), DOWN, UP), took())
    }

    @Test
    fun aRestingFingerIsARightClickWhenItIsLifted() {
        down(250, 875)
        slide(255, 875, 80) // Fingers slip while they come down
        pass(500)
        assertEquals(1, buzzed)
        assertEquals("it may still become a drag", emptyList<Input>(), took())
        slide(263, 881, 40) // and while they are lifted.
        up()
        pass(500)
        assertEquals(listOf(place(250, 875)) + RIGHT_CLICK, took())
        assertEquals(1, buzzed)
    }

    @Test
    fun aRestingFingerThatMovesDrags() {
        down(250, 875)
        pass(500)
        slide(400, 1000, 200)
        assertEquals(listOf(place(250, 875), DOWN), sent.take(2))
        assertTrue(took().drop(2).run { isNotEmpty() && all { it is Input.Move } })
        pass(2000)
        slide(420, 1000, 40)
        up()
        val end = took()
        assertEquals(listOf(place(420, 1000), UP), end.takeLast(2))
        assertEquals(1, end.count { it is Input.Press })
        assertEquals("text is typed where the drag began", place(250, 875), Input.Move(gestures.clickX, gestures.clickY))
        pass(500)
        tap(250, 875)
        pass(300)
        assertEquals("the next tap is a click of its own", listOf(place(250, 875), DOWN, UP), took())
    }

    @Test
    fun aLongHoldThatNobodyNoticedInTimeIsARightClickToo() {
        down(250, 875)
        now += 700 // The phone was busy and drew no picture.
        up()
        assertEquals(listOf(place(250, 875)) + RIGHT_CLICK, took())
        down(250, 875)
        now += 700
        slide(400, 1000, 200)
        up()
        assertEquals("and a drag", listOf(place(250, 875), DOWN, UP), took().run { take(2) + last() })
    }

    @Test
    fun twoFingersTapForARightClickBetweenThem() {
        down(200, 900, 0)
        pass(30)
        down(300, 1000, 1)
        pass(40)
        slide(309, 1008, 24, 1) // They slip a little.
        pass(30)
        up(0)
        pass(20)
        up(1)
        pass(500)
        assertEquals(listOf(place(250, 950)) + RIGHT_CLICK, took())
        assertEquals("the picture stays where it is", 1f, view.zoom, 0f)
        assertEquals(0, buzzed)
    }

    @Test
    fun twoFingersThatStayAreNoTap() {
        down(200, 900, 0)
        down(300, 1000, 1)
        pass(700)
        up(0)
        up(1)
        pass(500)
        down(200, 900, 0)
        pass(600)
        assertEquals("the first one has rested already", 1, buzzed)
        down(300, 1000, 1)
        pass(60)
        up(1)
        up(0)
        pass(500)
        down(200, 900, 0)
        down(500, 1800, 1) // This one is beside the picture.
        pass(60)
        up(1)
        up(0)
        pass(500)
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun aFingerThatOnlyPassesByOpensNoMenu() {
        down(500, 1200, 0)
        slide(500, 1000, 240, 0)
        assertTrue("one finger scrolls", took().any { it is Input.Wheel })
        down(300, 1000, 1)
        pass(60)
        up(1)
        up(0)
        pass(500)
        down(200, 900, 0)
        down(300, 1000, 1)
        slide(600, 1200, 240, 1)
        assertTrue("two fingers zoom", view.zoom > 1.5f)
        down(800, 1000, 2)
        pass(60)
        up(2)
        up(1)
        up(0)
        pass(500)
        assertEquals(emptyList<Input>(), took().filter { it is Input.Press })
        assertEquals(0, buzzed)
    }

    @Test
    fun theNextTapCanBeARightClick() {
        gestures.rightNext = true
        down(500, 1000)
        slide(500, 900, 240)
        pass(100)
        up()
        assertTrue("scrolling is no tap", gestures.rightNext && took().none { it is Input.Press })
        tap(500, 200)
        assertTrue("beside the picture is no tap either", gestures.rightNext && took().isEmpty())
        tap(250, 875)
        assertEquals(listOf(place(250, 875)) + RIGHT_CLICK, took())
        assertTrue(!gestures.rightNext)
        pass(100)
        tap(250, 875)
        pass(300)
        assertEquals(listOf(place(250, 875), DOWN, UP), took())
        gestures.rightNext = true
        down(250, 875)
        pass(600)
        up()
        assertEquals(listOf(place(250, 875)) + RIGHT_CLICK, took())
        assertTrue("one is enough", !gestures.rightNext)
    }

    @Test
    fun nothingHappensBesideThePictureButItsEdgeIsEasyToHit() {
        tap(500, 200)
        down(500, 1800)
        pass(600)
        up()
        assertEquals(emptyList<Input>(), took())
        assertEquals(0, buzzed)
        tap(500, 740)
        assertEquals(Input.Move(32768, 0), took().first())
    }

    @Test
    fun oneFingerScrollsWhatIsUnderIt() {
        down(500, 1000)
        slide(500, 900, 240)
        pass(100)
        up()
        val all = took()
        assertEquals(place(500, 1000), all.first())
        assertTrue("$all", all.drop(1).all { it is Input.Wheel && it.dx == 0 && it.dy < 0 })
        // 100 pixels less the first 8 are 184 pixels of the PC, almost two notches.
        assertEquals(-220.0, all.wheel.sumOf { it.dy }.toDouble(), 15.0)
        pass(500)
        assertEquals("a finger that rests at the end gives no momentum", emptyList<Input>(), took())
    }

    @Test
    fun sidewaysScrollingGoesTheOtherWayAndStaysStraight() {
        down(600, 1000)
        slide(400, 1040, 200)
        pass(100)
        up()
        assertTrue(took().drop(1).all { it is Input.Wheel && it.dx > 0 && it.dy == 0 })
    }

    @Test
    fun aFastScrollRollsOnAndATouchStopsItWithoutAClick() {
        down(500, 1200)
        slide(500, 900, 120)
        up()
        val before = took().wheel.sumOf { it.dy }
        pass(200)
        val rolled = took().wheel.sumOf { it.dy }
        assertTrue("$before then $rolled", rolled < before / 3)
        tap(500, 1000)
        pass(600)
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun momentumEndsByItself() {
        down(500, 1200)
        slide(500, 900, 120)
        up()
        pass(3000)
        took()
        pass(200)
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun momentumHasALimit() {
        down(500, 1200)
        slide(500, 600, 16) // No finger is that fast, but a busy phone may report its movements late.
        up()
        took()
        pass(3000)
        // 8 pixels in a millisecond fade away within 300 milliseconds: 4900 pixels of the PC, 49 notches.
        assertEquals(-5890.0, took().wheel.sumOf { it.dy }.toDouble(), 60.0)
    }

    @Test
    fun aTapAndADragAtOnceHoldTheButton() {
        tap(300, 900)
        pass(120)
        down(306, 905)
        slide(500, 1000, 200)
        assertEquals(listOf(place(300, 900), DOWN), sent.take(2))
        assertTrue(took().drop(2).all { it is Input.Move })
        pass(300)
        up()
        assertEquals("only one press for the whole drag", listOf(UP), took())
    }

    @Test
    fun aDragToTheEdgeBringsTheRestIntoView() {
        view.zoom(4f, 500f, 1000f)
        val left = view.left
        tap(500, 1000)
        pass(100)
        down(500, 1000)
        slide(990, 1000, 160)
        took()
        pass(400)
        assertTrue(view.left < left - 50)
        val moves = took().filterIsInstance<Input.Move>()
        assertTrue(moves.zipWithNext().all { (a, b) -> a.x < b.x })
    }

    @Test
    fun aTapThenAFingerThatStaysHoldsTheButton() {
        tap(300, 900)
        pass(100)
        down(300, 900)
        pass(600)
        assertEquals(1, buzzed)
        assertEquals(listOf(place(300, 900), DOWN), took())
        up()
        assertEquals(listOf(UP), took())
    }

    @Test
    fun twoFingersZoomAndMoveThePictureOnly() {
        down(400, 1000, 0)
        down(600, 1000, 1)
        slide(700, 1000, 100, 1)
        slide(300, 1000, 100, 0)
        assertTrue("${view.zoom}", view.zoom in 1.8f..2f)
        val left = view.left
        slide(400, 1000, 100, 0)
        slide(800, 1000, 100, 1)
        assertTrue(view.left > left)
        up(0)
        slide(200, 700, 100, 1)
        up(1)
        pass(500)
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun twoFingersThatStayApartDoNotZoom() {
        view.zoom(3f, 500f, 1000f)
        val zoom = view.zoom
        down(400, 1000, 0)
        down(600, 1000, 1)
        repeat(10) {
            fingers[0] = at(400 + it * 10, 1000 + it % 3)
            fingers[1] = at(600 + it * 10, 1000)
            touch()
        }
        assertEquals(zoom, view.zoom, 0f)
    }

    @Test
    fun almostTheWholePictureBecomesTheWholePicture() {
        view.zoom(2f, 500f, 1000f)
        down(200, 1000, 0)
        down(600, 1000, 1)
        slide(400, 1000, 200, 1)
        assertTrue("${view.zoom}", view.zoom in 1f..1.06f)
        up(1)
        assertEquals(1f, view.zoom, 0f)
    }

    @Test
    fun aGestureThatIsCutOffReleasesEverything() {
        tap(300, 900)
        pass(100)
        down(300, 900)
        slide(500, 900, 100)
        took()
        gestures.cancel()
        assertEquals(listOf(Input.Release), took())
        slide(600, 900, 100)
        up()
        pass(500)
        assertEquals("the rest of the gesture does nothing", emptyList<Input>(), took())
        tap(300, 900)
        assertEquals(listOf(place(300, 900), DOWN), took())
    }

    @Test
    fun movesNeverComeFasterThan125ASecond() {
        tap(300, 900)
        pass(100)
        down(300, 900)
        repeat(1000) {
            now++
            fingers[0] = at(320 + it / 2, 1000)
            touch()
        }
        val times = sentAt.zip(sent).filter { it.second is Input.Move }.map { it.first }.drop(2)
        assertTrue("${times.size}", times.size in 100..126)
        assertTrue(times.zipWithNext().all { (a, b) -> b - a >= 8 })
    }

    @Test
    fun textIsTypedAtTheLastClickOrElseAtThePointer() {
        gestures.pointer(300, 400)
        assertEquals(300 to 400, gestures.clickX to gestures.clickY)
        tap(500, 1000)
        gestures.pointer(300, 400)
        assertEquals(Input.Move(gestures.clickX, gestures.clickY), place(500, 1000))
    }

    @Test
    fun aThumbBesideThePictureDoesNotDisturbTheOtherHand() {
        down(500, 1800, 0)
        pass(700)
        down(250, 875, 1)
        pass(60)
        up(1)
        pass(300)
        assertEquals(listOf(place(250, 875), DOWN, UP), took())
        down(250, 875, 1)
        pass(600)
        up(1)
        assertEquals(listOf(place(250, 875)) + RIGHT_CLICK, took())
        down(400, 1000, 1)
        down(500, 1000, 2)
        slide(900, 1000, 200, 2)
        assertTrue("${view.zoom}", view.zoom > 2)
        up(2)
        up(1)
        up(0)
        pass(500)
        assertEquals(emptyList<Input>(), took())
        tap(250, 875)
        assertEquals("the thumb counts again", DOWN, took().last())
    }

    @Test
    fun aFingerThatIsDoneDoesNotDisturbTheNextOne() {
        down(500, 1800, 0)
        pass(100)
        repeat(2) {
            down(250, 875, 1)
            pass(60)
            up(1)
            pass(300)
        }
        assertEquals("only the first tap was one of two fingers", listOf(place(250, 875), DOWN, UP), took())
        up(0)
        down(600, 1100, 0)
        pass(600)
        repeat(2) {
            down(250, 875, 1)
            pass(60)
            up(1)
            pass(300)
        }
        assertEquals("the same with one that rests on the picture", listOf(place(250, 875), DOWN, UP), took())
    }

    @Test
    fun oneFingerStaysAndTheOtherSpreadsAgain() {
        down(300, 1000, 0)
        down(400, 1000, 1)
        slide(600, 1000, 200, 1)
        val once = view.zoom
        up(1)
        pass(100)
        down(400, 1000, 1)
        slide(600, 1000, 200, 1)
        assertTrue("$once then ${view.zoom}", view.zoom > once * 1.5f)
        up(1)
        up(0)
        pass(500)
        assertEquals(emptyList<Input>(), took())
    }

    // The phone as a touchpad

    private fun pad(run: () -> Unit) {
        gestures.touchpad = true
        run()
    }

    @Test
    fun aRestingFingerOnTheTouchpadIsARightClickAtThePointer() = pad {
        down(500, 1900)
        slide(504, 1902, 96) // It slips while it comes down.
        pass(400)
        assertEquals(1, buzzed)
        slide(508, 1902, 24)
        up()
        assertEquals("without moving the pointer", RIGHT_CLICK, took())
        gestures.rightNext = true
        down(500, 1900)
        pass(60)
        up()
        pass(300)
        assertEquals(RIGHT_CLICK, took())
    }

    @Test
    fun slowAndExactMovesOnTheTouchpadNeverClick() = pad {
        for (far in listOf(3, 6, 12)) {
            down(500, 1000)
            slide(500 + far, 1000, 300 + far * 50)
            pass(500)
            up()
            pass(500)
            assertTrue("$far", took().run { isNotEmpty() && all { it is Input.Nudge } })
        }
        assertEquals(0, buzzed)
    }

    @Test
    fun aSmallCorrectionAfterARestIsNoRightClick() = pad {
        down(500, 1000)
        pass(600)
        slide(503, 1000, 56)
        pass(200)
        up()
        pass(500)
        val all = took()
        assertTrue("$all", all.isNotEmpty() && all.all { it is Input.Nudge })
        assertEquals(6, all.filterIsInstance<Input.Nudge>().sumOf { it.dx })
    }

    @Test
    fun aFingerThatSlippedDoesNotMakeThePointerJump() = pad {
        down(500, 1000)
        slide(506, 1000, 96)
        pass(200)
        slide(510, 1000, 400)
        up()
        val way = took().filterIsInstance<Input.Nudge>().sumOf { it.dx }
        assertTrue("$way pixels of the PC for 4 of the phone", way in 7..10)
    }

    @Test
    fun theTouchpadMovesThePointerAndFastMovesGoFurther() = pad {
        down(500, 300)
        pass(130)
        slide(520, 300, 400)
        up()
        val slow = took().filterIsInstance<Input.Nudge>().sumOf { it.dx }
        assertTrue("$slow", slow in 38..46)
        pass(300)
        down(500, 300)
        slide(700, 300, 80)
        up()
        val fast = took().filterIsInstance<Input.Nudge>().sumOf { it.dx }
        assertTrue("$fast", fast in 800..1000)
        pass(500)
        assertEquals("moving is not clicking", emptyList<Input>(), took())
    }

    @Test
    fun aTapOnTheTouchpadClicksAtThePointer() = pad {
        down(500, 1900)
        pass(50)
        fingers[0] = at(504, 1902)
        touch()
        up()
        assertEquals("a slip does not move the pointer", listOf(DOWN), took())
        pass(300)
        assertEquals(listOf(UP), took())
    }

    @Test
    fun twoFingersTapScrollAndZoomOnTheTouchpad() = pad {
        down(400, 1000, 0)
        pass(20)
        down(600, 1000, 1)
        pass(60)
        up(0)
        up(1)
        assertEquals(RIGHT_CLICK, took())

        down(400, 1000, 0)
        down(600, 1000, 1)
        repeat(30) {
            pass(8)
            fingers[0] = at(400, 1000 + it * 4)
            fingers[1] = at(600, 1000 + it * 4)
            touch()
        }
        assertTrue(took().run { isNotEmpty() && all { it is Input.Wheel && it.dy > 0 } })
        up(0)
        up(1)
        pass(3000)
        took()

        gestures.pointer(16384, 32768)
        down(400, 1000, 0)
        down(600, 1000, 1)
        slide(800, 1000, 200, 1)
        assertTrue(view.zoom > 1.5f)
        up(0)
        up(1)
        pass(500)
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun aTapAndADragOnTheTouchpadHoldTheButton() = pad {
        down(500, 300)
        pass(50)
        up()
        pass(100)
        down(200, 1500)
        slide(300, 1500, 200)
        up()
        val all = took()
        assertEquals(DOWN, all.first())
        assertEquals(UP, all.last())
        assertTrue(all.drop(1).dropLast(1).all { it is Input.Nudge })
        assertEquals(2, all.count { it is Input.Press })
    }

    @Test
    fun aThumbOnTheTouchpadDisturbsOnlyTheFirstTouch() = pad {
        down(100, 1500, 0)
        pass(900)
        down(500, 300, 1)
        pass(60)
        up(1)
        pass(300)
        assertEquals("two fingers, but one was there for long", emptyList<Input>(), took())
        down(500, 300, 1)
        pass(600) // It may wait before it moves.
        slide(700, 300, 200, 1)
        up(1)
        pass(300)
        assertTrue(took().run { isNotEmpty() && all { it is Input.Nudge } })
        down(500, 300, 1)
        pass(60)
        up(1)
        pass(300)
        assertEquals("only one finger tapped", listOf(DOWN, UP), took())
    }

    @Test
    fun aFingerThatRestsForLongOnTheTouchpadDoesNothing() = pad {
        down(500, 300)
        pass(1600)
        up()
        pass(500)
        assertEquals(emptyList<Input>(), took())
        down(500, 300)
        pass(1600)
        slide(504, 300, 200)
        up()
        pass(500)
        assertTrue("but it can still move the pointer", took().run { isNotEmpty() && all { it is Input.Nudge } })
    }
}
