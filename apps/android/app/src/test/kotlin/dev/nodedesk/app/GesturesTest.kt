package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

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
    private val gestures = Gestures(view, Outbox { sent += it; sentAt += now }, 1f, { buzzed++ }, {})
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
        assertEquals("nothing waits for a second tap", listOf(Input.Move(16384, 16384), DOWN, UP), took())
        pass(500)
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun twoTapsAreADoubleClickInExactlyTheSamePlace() {
        tap(250, 875)
        pass(120)
        tap(258, 869)
        assertEquals(List(2) { listOf(place(250, 875), DOWN, UP) }.flatten(), took())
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

    /** Two small buttons can be closer to each other than a finger is wide. */
    @Test
    fun afterAPauseANearbyTapIsAPlaceOfItsOwn() {
        for ((pause, second) in listOf(300 to place(250, 875), 301 to place(265, 875), 380 to place(265, 875))) {
            tap(250, 875)
            pass(pause)
            took()
            tap(265, 875)
            assertEquals("$pause", listOf(second, DOWN, UP), took())
            pass(1000)
        }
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
        // 8 pixels in a millisecond fade away within 300 milliseconds: 4800 pixels of the PC, 48 notches.
        assertEquals(-5760.0, took().wheel.sumOf { it.dy }.toDouble(), 60.0)
    }

    @Test
    fun aTapAndADragAtOnceOnlyScrolls() {
        tap(300, 900)
        pass(120)
        took()
        down(306, 905)
        slide(306, 1050, 200)
        pass(100)
        up()
        val all = took()
        assertEquals(place(306, 905), all.first())
        assertTrue("holding is for dragging there", all.drop(1).run { isNotEmpty() && all { it is Input.Wheel } })
    }

    @Test
    fun aDragToTheEdgeBringsTheRestIntoView() {
        view.zoom(4f, 500f, 1000f)
        val left = view.left
        down(500, 1000)
        pass(500)
        slide(990, 1000, 160)
        took()
        pass(400)
        assertTrue(view.left < left - 50)
        val moves = took().filterIsInstance<Input.Move>()
        assertTrue(moves.zipWithNext().all { (a, b) -> a.x < b.x })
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
        down(300, 900)
        pass(500)
        slide(500, 900, 100)
        assertTrue(DOWN in took())
        gestures.cancel()
        assertEquals(listOf(Input.Release), took())
        slide(600, 900, 100)
        up()
        pass(500)
        assertEquals("the rest of the gesture does nothing", emptyList<Input>(), took())
        tap(300, 900)
        assertEquals(listOf(place(300, 900), DOWN, UP), took())
    }

    @Test
    fun movesNeverComeFasterThan125ASecond() {
        down(300, 900)
        pass(500)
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
        gestures.clickedAt(5000, 6000)
        gestures.pointer(300, 400)
        assertEquals("a real mouse clicks too", 5000 to 6000, gestures.clickX to gestures.clickY)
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
        assertEquals("the thumb counts again", listOf(place(250, 875), DOWN, UP), took())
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
        assertTrue("nothing is clicked or scrolled", took().all { it is Input.Move })
    }

    @Test
    fun aTapThenAFingerThatStaysOnTheTouchpadHoldsTheButton() = pad {
        tap(300, 900)
        pass(100)
        down(300, 900)
        pass(600)
        assertEquals(1, buzzed)
        assertEquals(listOf(DOWN), took())
        up()
        assertEquals(listOf(UP), took())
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

    // Zooming goes to where the fingers are

    private fun spread(a: Point, b: Point, toA: Point, toB: Point) {
        fingers[0] = a
        touch()
        fingers[1] = b
        touch()
        for (n in 1..25) {
            pass(8)
            fingers[0] = a + (toA - a) * (n / 25f)
            fingers[1] = b + (toB - b) * (n / 25f)
            touch()
        }
    }

    /** The place of the PC below the middle of the fingers. */
    private fun below(at: Point) = view.pcX(at.x) to view.pcY(at.y)
    private fun assertThere(place: Pair<Int, Int>, at: Point) {
        assertEquals(at.x, view.xOf(place.first), 0.5f)
        assertEquals(at.y, view.yOf(place.second), 0.5f)
    }

    private fun pointerSeen() = Point(view.xOf(gestures.pointerX), view.yOf(gestures.pointerY)).let { view.outside(it, 0f).length < 1f }

    @Test
    fun zoomGoesToTheFingersAndNotToThePointer() {
        for (touchpad in listOf(false, true)) {
            view.whole()
            gestures.touchpad = touchpad
            gestures.pointer(1000, 32768)
            val place = below(at(800, 980))
            // They also move while they spread.
            spread(at(760, 980), at(840, 980), at(640, 940), at(920, 1060))
            assertTrue("${view.zoom}", view.zoom > 2.5f)
            assertThere(place, at(780, 1000))
            val (left, top) = view.left to view.top
            up(0)
            up(1)
            assertEquals("the picture stays there", left to top, view.left to view.top)
            assertTrue("the right side is seen", view.pcX(0f) > 30000)
            val sent = took()
            if (touchpad) {
                assertEquals("one movement and nothing else", listOf(Input.Move(gestures.pointerX, gestures.pointerY)), sent)
                assertTrue("comfortably", view.outside(Point(view.xOf(gestures.pointerX), view.yOf(gestures.pointerY)), 50f).length < 1f)
            } else assertEquals(emptyList<Input>(), sent)
            // The PC tells late where the pointer was, and then where it is.
            val now = gestures.pointerX to gestures.pointerY
            gestures.pointer(1000, 32768)
            gestures.pointer(1010, 32768)
            gestures.pointer(now.first, now.second)
            assertEquals("no message brings it back", left to top, view.left to view.top)
            pass(500)
            assertEquals(emptyList<Input>(), took())
        }
    }

    @Test
    fun aPointerThatCanStillBeSeenStaysWhereItIs() = pad {
        gestures.pointer(below(at(500, 1000)).first, 32768)
        spread(at(450, 1000), at(550, 1000), at(400, 1000), at(600, 1000))
        up(0)
        up(1)
        pass(300)
        assertTrue(view.zoom > 1.5f)
        assertEquals(emptyList<Input>(), took())
        spread(at(300, 1000), at(700, 1000), at(480, 1000), at(520, 1000))
        up(0)
        up(1)
        assertEquals("the whole picture has no hidden pointer", emptyList<Input>(), took())
        assertEquals(1f, view.zoom, 0f)
    }

    @Test
    fun zoomingAtTheEdgeLeavesNoGap() {
        for (touchpad in listOf(false, true)) {
            view.whole()
            gestures.touchpad = touchpad
            val place = below(at(940, 1000))
            spread(at(900, 1000), at(980, 1000), at(600, 1000), at(990, 1000))
            assertThere(place, at(795, 1000))
            assertTrue(view.xOf(EDGE) >= 999.5f)
            spread(at(20, 1000), at(120, 1000), at(20, 1000), at(500, 1000))
            assertTrue(view.xOf(0) <= 0.5f)
            up(0)
            up(1)
            assertTrue(took().none { it is Input.Press || it is Input.Wheel })
        }
    }

    @Test
    fun afterAZoomThePointerGoesOnWhereItIsSeen() = pad {
        gestures.pointer(1000, 32768)
        spread(at(760, 1000), at(840, 1000), at(600, 1000), at(1000, 1000))
        up(0)
        up(1)
        val from = gestures.pointerX
        took()
        down(500, 1500)
        slide(520, 1500, 200)
        up()
        assertTrue(took().all { it is Input.Nudge })
        val left = view.left
        gestures.pointer(EDGE, gestures.pointerY)
        assertTrue("now the picture follows the pointer again", from < EDGE && view.left < left && pointerSeen())
    }

    // Two and three fingers

    @Test
    fun twoFingersScrollTheWholePictureAndMoveAZoomedOne() {
        spread(at(400, 1100), at(600, 1100), at(400, 950), at(600, 950))
        assertEquals(1f, view.zoom, 0f)
        val all = took()
        assertEquals("what is between them scrolls", place(500, 1100), all.first())
        assertTrue(all.drop(1).run { isNotEmpty() && all { it is Input.Wheel && it.dy < 0 } })
        pass(100)
        up(0)
        up(1)
        pass(500)
        took()
        view.zoom(3f, 500f, 1000f)
        val before = view.left
        spread(at(400, 1000), at(600, 1000), at(500, 1000), at(700, 1000))
        assertEquals("the picture follows them", before + 100, view.left, 1f)
        up(0)
        up(1)
        pass(500)
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun threeFingersTapForOneMiddleClick() {
        val middle = listOf(Input.Press(Button.Middle, true), Input.Press(Button.Middle, false))
        for (touchpad in listOf(false, true)) for (order in listOf(listOf(0, 1, 2), listOf(2, 0, 1), listOf(1, 2, 0), emptyList())) {
            gestures.touchpad = touchpad
            down(300, 900, 0)
            pass(40)
            down(400, 900, 1)
            pass(40)
            down(500, 900, 2)
            pass(60)
            for (finger in order) {
                up(finger)
                pass(20)
            }
            fingers.clear() // All in the same moment.
            touch()
            pass(500)
            val all = took()
            assertEquals("$touchpad $order", middle, all.filter { it is Input.Press })
            if (!touchpad) assertEquals(place(400, 900), all.first())
        }
        assertEquals(0, buzzed)
    }

    @Test
    fun aThirdFingerThatComesLateIsAnAccident() {
        for (wait in listOf(140 to 1, 160 to 0)) {
            down(300, 900, 0)
            down(400, 900, 1)
            pass(wait.first)
            down(500, 900, 2)
            pass(50)
            for (finger in 2 downTo 0) up(finger)
            pass(500)
            assertEquals("${wait.first}", wait.second * 2, took().count { it is Input.Press })
        }
        for (last in 3..5) {
            for (finger in 0..last) down(300 + finger * 100, 900, finger)
            pass(50)
            for (finger in 0..last) up(finger)
            pass(500)
            assertEquals("a whole hand means nothing", emptyList<Input>(), took())
        }
    }

    private fun swipe(x: Int, y: Int): List<Deed> {
        val all = mutableListOf<Deed>()
        gestures.act = { all += it }
        for (n in 0..2) down(400 + n * 100, 1000, n)
        for (step in 1..10) {
            pass(10)
            for (n in 0..2) fingers[n] = at(400 + n * 100 + x * step / 10, 1000 + y * step / 10)
            touch()
        }
        for (n in 0..2) up(n)
        pass(500)
        assertEquals("nothing is clicked or scrolled", emptyList<Input>(), took())
        return all
    }

    @Test
    fun threeFingersSwipeOnce() {
        for (touchpad in listOf(false, true)) {
            gestures.touchpad = touchpad
            assertEquals("it comes from the right", listOf(Action.NextDesktop), swipe(-90, 10))
            assertEquals(listOf(Action.PreviousDesktop), swipe(90, 10))
            assertEquals(listOf(Action.AllWindows), swipe(10, -200))
            assertEquals("some phones take a picture then", emptyList<Action>(), swipe(10, 200))
            assertEquals("too short", emptyList<Action>(), swipe(40, 0))
        }
    }

    @Test
    fun gesturesDoWhatThePersonHasChosen() {
        gestures.actions = FIRST + mapOf(
            Gesture.Hold to Action.Keyboard, Gesture.TwoTap to Action.DoubleClick, Gesture.ThreeTap to Action.Nothing,
            Gesture.Down to Action.Desktop, Gesture.Left to Action.Copy,
        )
        assertEquals(listOf(Action.Desktop), swipe(0, 100))
        assertEquals(listOf(Action.Copy), swipe(-100, 0))
        val all = mutableListOf<Deed>()
        gestures.act = { all += it }
        down(250, 875)
        pass(600)
        up()
        assertEquals(listOf(Action.Keyboard), all)
        assertEquals(1, buzzed)
        assertEquals(emptyList<Input>(), took())
        down(250, 875)
        pass(600)
        slide(400, 1000, 100)
        up()
        assertEquals("it still drags", listOf(place(250, 875), DOWN), took().take(2))
        assertEquals(1, all.size)
        down(200, 900, 0)
        down(300, 900, 1)
        pass(60)
        up(0)
        up(1)
        assertEquals(listOf(place(250, 900), DOWN, UP, DOWN, UP), took())
        for (n in 0..2) down(300 + n * 100, 900, n)
        pass(60)
        for (n in 0..2) up(n)
        assertEquals(emptyList<Input>(), took())
        gestures.actions = FIRST + (Gesture.Hold to Action.Nothing)
        gestures.touchpad = true
        buzzed = 0
        down(250, 875)
        pass(600)
        up()
        assertEquals("nothing happens, so nothing is felt", 0, buzzed)
        assertEquals(emptyList<Input>(), took())
    }

    /** Two fingers that move so far together and may go on for some way. Returns what they did besides sending something. */
    private fun sweep(vararg way: Pair<Int, Int>): List<Deed> {
        val all = mutableListOf<Deed>()
        gestures.act = { all += it }
        for (n in 0..1) down(450 + n * 100, 1000, n)
        for ((x, y) in way) {
            val from = fingers.toMap()
            for (step in 1..10) {
                pass(10)
                for ((n, place) in from) fingers[n] = place + at(x, y) * (step / 10f)
                touch()
            }
        }
        for (n in 0..1) up(n)
        pass(1500)
        return all
    }

    @Test
    fun twoFingersScrollSidewaysUntilThePersonWantsSomethingElse() {
        for (touchpad in listOf(false, true)) {
            gestures.touchpad = touchpad
            gestures.actions = FIRST
            assertEquals(emptyList<Deed>(), sweep(-100 to 10))
            // What was too little to be sent before may still come.
            assertTrue("$touchpad", took().wheel.run { isNotEmpty() && all { it.dx > 0 && it.dy < 6 } })
            gestures.actions = FIRST + mapOf(Gesture.TwoLeft to Action.NextDesktop, Gesture.TwoRight to Mine(1, "Notes", setOf(Vk.CTRL), 'K'.code))
            assertEquals(listOf(Action.NextDesktop), sweep(-100 to 10))
            assertEquals("once, however far they go", listOf(gestures.actions[Gesture.TwoRight]), sweep(100 to -20, 200 to 0))
            assertEquals("and once if they come back or go on up", listOf(Action.NextDesktop), sweep(-100 to 0, 200 to 0, 0 to 200))
            assertEquals("nothing scrolls or clicks", emptyList<Input>(), took())
            assertEquals("too short, and no tap either", emptyList<Deed>(), sweep(-40 to 0))
            assertEquals(emptyList<Input>(), took())
            assertEquals(emptyList<Deed>(), sweep(20 to -150))
            assertTrue("up and down go on scrolling", took().wheel.run { isNotEmpty() && all { it.dy < 0 && it.dx < 6 } })
            assertEquals("that is not clearly sideways", emptyList<Deed>(), sweep(-100 to 90))
            assertTrue(took().wheel.run { isNotEmpty() && all { it.dy > 0 && it.dx < 6 } })
        }
    }

    @Test
    fun oneSideCanScrollWhileTheOtherDoesSomething() {
        gestures.actions = FIRST + (Gesture.TwoLeft to Action.Copy)
        assertEquals(emptyList<Deed>(), sweep(100 to 0))
        assertTrue(took().wheel.run { isNotEmpty() && all { it.dx < 0 } })
        assertEquals(listOf(Action.Copy), sweep(-100 to 0))
        gestures.actions = FIRST + (Gesture.TwoLeft to Action.Nothing)
        took()
        assertEquals(emptyList<Deed>(), sweep(-100 to 0))
        assertEquals("nothing is nothing", emptyList<Input>(), took())
        gestures.actions = FIRST + (Gesture.TwoLeft to Action.RightClick)
        sweep(-100 to 0)
        assertEquals("where the fingers began", listOf(place(500, 1000)) + RIGHT_CLICK, took())
    }

    @Test
    fun twoFingersThatSwipeStillMoveAZoomedPictureAndZoom() {
        gestures.actions = FIRST + mapOf(Gesture.TwoLeft to Action.Copy, Gesture.TwoRight to Action.Copy)
        val all = mutableListOf<Deed>()
        gestures.act = { all += it }
        spread(at(450, 1000), at(550, 1000), at(300, 1000), at(700, 1000))
        up(0)
        up(1)
        assertTrue(view.zoom > 2)
        val before = view.left
        assertEquals("there is something to move", emptyList<Deed>(), sweep(-100 to 0))
        assertEquals(before - 100, view.left, 1f)
        assertEquals(emptyList<Deed>(), all)
        assertEquals(emptyList<Input>(), took())
        // The touchpad has never moved the picture with two fingers.
        gestures.touchpad = true
        assertEquals(listOf(Action.Copy), sweep(-100 to 0))
        assertEquals(before - 100, view.left, 1f)
    }

    @Test
    fun aFingerThatComesBackDoesNotSwipeASecondTime() {
        gestures.actions = FIRST + mapOf(Gesture.TwoLeft to Action.Copy, Gesture.TwoRight to Action.Copy)
        for (touchpad in listOf(false, true)) {
            gestures.touchpad = touchpad
            val all = mutableListOf<Deed>()
            gestures.act = { all += it }
            // It scrolled, one finger was lifted and came back.
            for (n in 0..1) down(450 + n * 100, 1000, n)
            slide(450, 900, 80, 0)
            up(1)
            pass(100)
            down(550, 900, 1)
            for (step in 1..10) {
                pass(10)
                for (n in 0..1) fingers[n] = at(450 + n * 100 - step * 15, 900)
                touch()
            }
            for (n in 0..1) up(n)
            pass(1500)
            assertEquals("$touchpad", emptyList<Deed>(), all)
        }
    }

    /** Three fingers that already move while they come down are three fingers, and not two that swipe. */
    @Test
    fun twoFingersThatSwipeWaitForAThirdOne() {
        gestures.actions = FIRST + mapOf(Gesture.TwoLeft to Action.Copy, Gesture.TwoRight to Action.Copy)
        for (touchpad in listOf(false, true)) for ((late, means) in listOf(100 to Action.NextDesktop, 170 to Action.Copy)) {
            gestures.touchpad = touchpad
            val all = mutableListOf<Deed>()
            gestures.act = { all += it }
            fun move(by: Int) {
                for (n in fingers.keys.toList()) fingers[n] = fingers.getValue(n) - at(by, 0)
                touch()
            }
            for (n in 0..1) down(600 + n * 100, 1000, n)
            repeat(late / 10) { pass(10); move(7) }
            down(500, 1000, 2)
            repeat(15) { pass(10); move(7) }
            for (n in 0..2) up(n)
            pass(1500)
            assertEquals("$touchpad $late", listOf(means), all)
            assertEquals(emptyList<Input>(), took())
        }
    }

    @Test
    fun aVeryQuickSwipeWithTwoFingersCountsToo() {
        gestures.actions = FIRST + (Gesture.TwoLeft to Action.Copy)
        for (moment in listOf(true, false)) for (touchpad in listOf(false, true)) {
            gestures.touchpad = touchpad
            val all = mutableListOf<Deed>()
            gestures.act = { all += it }
            for (n in 0..1) down(500 + n * 100, 1000, n)
            repeat(4) { pass(10); for (n in 0..1) fingers[n] = fingers.getValue(n) - at(20, 0); touch() }
            if (!moment) up(0)
            fingers.clear()
            touch()
            assertEquals("$moment $touchpad", listOf(Action.Copy), all)
            // Fingers that stop there and stay do not have to move again.
            all.clear()
            for (n in 0..1) down(500 + n * 100, 1000, n)
            repeat(4) { pass(10); for (n in 0..1) fingers[n] = fingers.getValue(n) - at(20, 0); touch() }
            pass(200)
            assertEquals(listOf(Action.Copy), all)
            fingers.clear()
            touch()
            pass(1500)
            assertEquals(1, all.size)
        }
        assertEquals(emptyList<Input>(), took())
    }

    @Test
    fun aFingerThatTouchesAgainWhileTheOthersLeaveDoesNothing() {
        gestures.actions = FIRST + (Gesture.TwoLeft to Action.Copy)
        for (touchpad in listOf(false, true)) for (count in 2..3) for (moves in listOf(0, 10)) {
            gestures.touchpad = touchpad
            val all = mutableListOf<Deed>()
            gestures.act = { all += it }
            for (n in 0 until count) down(500 + n * 100, 1000, n)
            repeat(10) { pass(20); for (n in 0 until count) fingers[n] = fingers.getValue(n) - at(10, 0); touch() }
            up(0)
            pass(40)
            down(400, 1000, 0)
            repeat(moves) { pass(10); for (n in 0 until count) fingers[n] = fingers.getValue(n) - at(0, 10); touch() }
            pass(40)
            for (n in 0 until count) up(n)
            pass(1500)
            assertEquals("$touchpad $count", 1, all.size)
            assertEquals("$touchpad $count", emptyList<Input>(), took())
        }
    }

    @Test
    fun threeFingersSwipeWhileThePageStillRolls() {
        for (touchpad in listOf(false, true)) {
            gestures.touchpad = touchpad
            for (n in 0..1) down(500 + n * 100, 850, n)
            repeat(10) { pass(10); for (n in 0..1) fingers[n] = fingers.getValue(n) + at(0, 25); touch() }
            fingers.clear()
            touch()
            pass(50)
            assertTrue(took().wheel.size > 9)
            val all = mutableListOf<Deed>()
            gestures.act = { all += it }
            for (n in 0..2) down(500 + n * 100, 1000, n)
            pass(20)
            took()
            repeat(10) { pass(10); for (n in 0..2) fingers[n] = fingers.getValue(n) - at(9, 0); touch() }
            fingers.clear()
            touch()
            pass(1500)
            assertEquals("$touchpad", listOf(Action.NextDesktop), all)
            assertEquals(emptyList<Input>(), took())
        }
    }

    // How the person wants it

    @Test
    fun thePointerIsAsFastAsThePersonWants() = pad {
        fun way(feel: Feel): Int {
            gestures.feel = feel
            down(500, 300)
            slide(700, 300, 80)
            up()
            pass(500)
            return took().filterIsInstance<Input.Nudge>().sumOf { it.dx }
        }
        val usual = way(Feel())
        assertEquals(usual / 2f, way(Feel(pointer = 0.5f)).toFloat(), 3f)
        assertEquals(usual * 3f, way(Feel(pointer = 3f)).toFloat(), 3f)
        assertEquals("200 pixels are 400 of the PC", 400f, way(Feel(faster = false)).toFloat(), 20f)
    }

    @Test
    fun scrollingIsAsFastAsThePersonWantsAndCanGoTheOtherWay() {
        fun way(feel: Feel): Int {
            gestures.feel = feel
            down(500, 1000)
            slide(500, 900, 240)
            pass(100)
            up()
            pass(500)
            return took().wheel.sumOf { it.dy }
        }
        val usual = way(Feel())
        assertEquals(usual / 2f, way(Feel(scroll = 0.5f)).toFloat(), 8f)
        assertEquals(usual * 3f, way(Feel(scroll = 3f)).toFloat(), 8f)
        assertEquals(-usual.toFloat(), way(Feel(reversed = true)).toFloat(), 8f)
    }

    @Test
    fun holdingTakesAsLongAsThePersonWants() {
        for (touchpad in listOf(false, true)) for (hold in listOf(250, 600, 1000)) {
            gestures.touchpad = touchpad
            gestures.feel = Feel(hold = hold.toLong())
            for ((time, button) in listOf(hold - 1 to Button.Left, hold to Button.Right)) {
                down(250, 875)
                pass(time)
                up()
                pass(600)
                assertEquals("$touchpad $hold $time", button, took().filterIsInstance<Input.Press>().first().button)
            }
        }
    }

    @Test
    fun aFingerMaySlipAsFarAsThePersonWants() {
        for (slip in listOf(4, 8, 24)) {
            gestures.feel = Feel(slip = slip.toFloat())
            for ((way, clicks) in listOf(slip - 1 to true, slip + 1 to false)) {
                down(500, 1000)
                pass(30)
                fingers[0] = at(500, 1000 + way)
                touch()
                pass(30)
                up()
                pass(3000)
                assertEquals("$slip $way", clicks, took().any { it is Input.Press })
            }
        }
    }

    @Test
    fun theFieldForTryingHearsWhatAGestureWas() {
        val did = mutableListOf<Did>()
        gestures.noticed = { did += it }
        fun after(run: () -> Unit) = did.clear().let { run(); pass(1000); did.toList() }
        assertEquals(listOf(Did.Click, Did.DoubleClick), after { tap(500, 1000); pass(100); tap(500, 1000) })
        assertEquals(listOf(Did.RightClick), after { down(500, 1000); pass(500); up() })
        assertEquals(listOf(Did.Drag), after { down(500, 1000); pass(500); slide(600, 1000, 80); up() })
        assertEquals(listOf(Did.Scroll), after { down(500, 1000); slide(500, 900, 80); up() })
        assertEquals(Did.Zoom, after { spread(at(450, 1000), at(550, 1000), at(300, 1000), at(700, 1000)); up(0); up(1) }.last())
    }

    @Test
    fun aClickSaysThatAFieldForTextMayFollow() {
        var taps = 0
        gestures.tapped = { taps++ }
        tap(500, 1000)
        assertEquals(1, taps)
        pass(1000)
        tap(500, 200)
        down(500, 1000)
        pass(600)
        up()
        down(500, 1000)
        slide(500, 900, 80)
        up()
        pass(3000)
        assertEquals("beside the picture, a right-click and scrolling are nothing to type into", 1, taps)
        gestures.touchpad = true
        tap(500, 200)
        assertEquals(2, taps)
    }

    /** Fingers that come, go and move as they like, a thousand times. The same number always does the same. */
    @Test
    fun whateverFingersDoNothingStaysPressedAndThePointerStaysInSight() {
        for (seed in 0..1000) {
            val chance = Random(seed)
            fingers.clear()
            touch()
            pass(3000)
            view.whole()
            gestures.touchpad = chance.nextBoolean()
            gestures.feel = Feel(chance.nextInt(2, 13) / 4f, chance.nextBoolean(), 1f, false, chance.nextLong(250, 1000), chance.nextInt(4, 25).toFloat())
            gestures.actions = FIRST.mapValues { (gesture) -> (Action.entries + Mine(1, "Notes", setOf(Vk.CTRL), 'K'.code)).filter(gesture::takes).random(chance) }
            gestures.pointer(chance.nextInt(EDGE), chance.nextInt(EDGE))
            took()
            repeat(chance.nextInt(1, 40)) {
                val finger = chance.nextInt(4)
                if (finger !in fingers || chance.nextInt(3) > 0) {
                    val to = Point(chance.nextFloat() * 1000, chance.nextFloat() * 2000)
                    val from = fingers[finger]
                    fingers[finger] = if (from == null) to else from + (to - from) * chance.nextFloat()
                } else fingers -= finger
                touch()
                pass(chance.nextInt(1, 200))
                // The PC follows.
                for (input in sent) if (input is Input.Move) gestures.pointer(input.x, input.y)
                sentAt.clear()
            }
            val zoom = view.zoom
            val (left, top) = view.left to view.top
            fingers.clear()
            touch()
            pass(3000)
            val all = took()
            for (button in Button.entries) {
                val presses = all.filterIsInstance<Input.Press>().filter { it.button == button }.map { it.down }
                assertEquals("$seed: down and up take turns", List(presses.size) { it % 2 == 0 }, presses)
                assertEquals("$seed: nothing stays pressed", 0, presses.size % 2)
            }
            for (input in all) if (input is Input.Move) assertTrue("$seed", input.x in 0..EDGE && input.y in 0..EDGE)
            if (gestures.touchpad && zoom > 1.1f && zoom == view.zoom && left to top == view.left to view.top && all.none { it is Input.Nudge })
                assertTrue("$seed: the pointer can be seen", pointerSeen())
        }
    }
}
