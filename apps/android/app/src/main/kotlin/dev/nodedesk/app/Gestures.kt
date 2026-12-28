package dev.nodedesk.app

import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.max

data class Point(val x: Float, val y: Float) {
    val length get() = hypot(x, y)
    operator fun plus(o: Point) = Point(x + o.x, y + o.y)
    operator fun minus(o: Point) = Point(x - o.x, y - o.y)
    operator fun times(by: Float) = Point(x * by, y * by)
}

// Lengths in dp, times in milliseconds.

/**
 * What a person can choose about the fingers. [pointer] and [scroll] make the movement larger, with [faster] fast
 * movements of the pointer go further still, and with [reversed] scrolling goes the other way round. [hold] is how long
 * a finger rests for the action of holding. One that moved further than [slip] no longer taps.
 */
data class Feel(
    val pointer: Float = 1f, val faster: Boolean = true, val scroll: Float = 1f, val reversed: Boolean = false,
    val hold: Long = 400, val slip: Float = 8f,
)

/** What a gesture was taken for. Only the field for trying in the settings asks. */
enum class Did { Click, DoubleClick, RightClick, MiddleClick, Pointer, Scroll, Drag, Zoom, Move }

/** So far two fingers move before they do something, however little one finger may slip. */
private const val SLOP = 8f

/** The least movement of a finger on the touchpad. */
private const val SLIP = 1.5f

/** Fingers slip while they are lifted. After a hold only a movement longer than so many slips is a drag. */
private const val GRIP = 1.5f

/** On the touchpad a movement after a hold counts if it is not over within this time. */
private const val LEAVING = 100

/** Two taps this close to each other mean the same place. */
private const val NEAR = 24f

/** This close to the picture still counts as its edge. */
private const val REACH = 16f

/** A drag moves the picture when it comes this close to the edge of the phone's screen. */
private const val BORDER = 40f

/** A place that has to be seen stays this far away from the edges. */
const val MARGIN = 56f

/** Two or three fingers that move this far swipe. */
private const val SWIPE = 48f

/** Two fingers that swipe go so many times further to the side than up or down. */
private const val ASIDE = 1.5f

/** The third finger comes this soon after the second one. Later it only touches the phone by accident. */
private const val THIRD = 150

/** After a tap on the touchpad the button stays down this long, because a drag may follow. */
private const val DRAG_WAIT = 220

/** A finger that comes back within this time hits exactly the place of the first tap, which makes it a double click. */
private const val SAME_PLACE = 300

/** A touch this short is a tap, even if it moved the pointer a little. */
private const val QUICK = 250

/** Two or three fingers may take this long for a tap. */
private const val PAIR_TAP = 500

/** A finger that goes on resting on the touchpad for this long after a hold wants nothing. */
private const val RESTS = 1100

/** One of two fingers may come back within this time and go on. */
private const val COME_BACK = 1000

/** How long momentum lasts. */
private const val ROLL = 300f

/** Momentum is never faster than this, in dp per millisecond. No finger is. */
private const val FASTEST = 8f

/** Pixels that one notch of the wheel scrolls on a PC without enlarged text. */
private const val NOTCH = 100f

/** Turns fingers on the glass into actions on the PC and movements of the picture. */
class Gestures(
    private val view: Viewport,
    private val out: Outbox,
    /** Pixels per dp. */
    private val dp: Float,
    private val buzz: () -> Unit,
    /** The picture was moved or zoomed. */
    private val moved: () -> Unit,
) {
    /** How the person wants it. */
    var feel = Feel()
    var actions: Map<Gesture, Deed> = FIRST

    /** A gesture has an action that is no click. */
    var act: (Deed) -> Unit = {}

    /** The person has clicked with a tap. A field for text may be there. */
    var tapped: (Long) -> Unit = {}
    var noticed: (Did) -> Unit = {}

    /** The phone is a touchpad for the pointer. Otherwise the fingers touch the picture itself. */
    var touchpad = false

    /** The next tap is a right click. */
    var rightNext = false

    /** Where the PC's pointer is, 0 to [EDGE]. */
    var pointerX = 0
        private set
    var pointerY = 0
        private set

    private enum class Doing {
        Nothing,

        /** One finger is down and may tap, rest or move. */
        Deciding,

        /** It rested. A right click follows when it is lifted, and a drag when it moves. */
        Held,

        /** The finger moves the pointer of the PC. */
        Pointing,
        Scrolling,
        Dragging,

        /** Two fingers are down and may tap, scroll or zoom. */
        Two,

        /** They went to the side, where they do something else than scrolling, but not far enough yet. A tap is over. */
        Sweeping,
        Zooming,

        /** Three fingers are down and may tap or swipe. */
        Three,

        /** Finished, but fingers are still down. */
        Waiting,
    }

    private var doing = Doing.Nothing
    private var count = 0
    private var main = 0

    /** The fingers that count, and those that only hold the phone until they are lifted. */
    private var own = emptySet<Int>()
    private val resting = mutableSetOf<Int>()

    /** Where and when the finger came down. With two fingers it is their middle. */
    private var start = Point(0f, 0f)
    private var startAt = 0L
    private var last = start
    private var lastAt = 0L

    /** Where one finger rests. It may have slipped a little since it came down. */
    private var rests = start

    /** When a finger that held began to move, or 0. */
    private var leavesAt = 0L

    /** Two fingers came down on the picture and did nothing else before. */
    private var fresh = false

    /** They have swiped. A third finger may still come, because then it is another gesture. */
    private var swiped: Gesture? = null

    /** This touch has done its action. A finger that comes back right after it does nothing. */
    private var acted = false

    /** The distance of two fingers. */
    private var gap = 1f
    private var pinching = false

    /** The part of the picture that the fingers hold. */
    private var held = start

    /** The person has zoomed or moved the picture since the first finger came down. */
    private var zoomed = false

    /** The pointer was the last thing that the fingers moved, so the picture follows it. */
    private var follows = false

    /** When two fingers last moved something, or several did their action or came down for nothing. */
    private var pairAt = Long.MIN_VALUE / 2

    /** The left button is down since the last tap or for a drag. */
    private var pressed = false
    private var tap = start
    private var tapAt = Long.MIN_VALUE / 2

    /** Where on the PC the last click was, 0 to [EDGE]. Before the first one it is where the pointer is. */
    var clickX = 0
        private set
    var clickY = 0
        private set
    private var clicked = false

    /** This finger came down right after a tap on the touchpad. */
    private var again = false

    /** Where the finger was in the last moments. */
    private val trail = ArrayDeque<Pair<Long, Point>>()
    private var sideways = false

    /** In pixels per millisecond. */
    private var speed = start
    private var rolling = false
    private var rollAt = 0L

    /** This finger came down to stop the momentum, or for something else that is no click. */
    private var caught = false
    private var tickAt = 0L

    private val slip get() = feel.slip * dp

    /** The PC's pointer is here now. */
    fun pointer(x: Int, y: Int) {
        val moves = x != pointerX || y != pointerY
        // Messages can be late. Whoever has zoomed in to another place since then wants to stay there.
        if (moves && touchpad && follows) view.reveal(x, y, MARGIN * dp)
        pointerX = x
        pointerY = y
        if (clicked) return
        clickX = x
        clickY = y
    }

    /** A real mouse has clicked there. */
    fun clickedAt(x: Int, y: Int) {
        clickX = x
        clickY = y
        clicked = true
    }

    /** All fingers that are down now. Call it whenever one of them changes. */
    fun touch(now: Long, all: Map<Int, Point>) {
        pass(now)
        resting.retainAll(all.keys)
        // A new finger does not wait for one that only holds the phone.
        if (doing == Doing.Waiting && now - pairAt > COME_BACK && all.keys.any { it !in own && it !in resting }) {
            resting += own.filter { it in all }
            doing = Doing.Nothing
            count = 0
        }
        val fingers = all - resting
        own = fingers.keys
        val before = count
        count = fingers.size
        if (before == 0) endZoom(now)
        val finger = fingers[main]
        when {
            count == 0 -> lift(now)
            before == 0 -> fingers.entries.first().let { main = it.key; land(now, it.value) }
            doing == Doing.Dragging -> if (finger != null) drag(now, finger) else drop()
            count > before -> if (!acted) two(fingers) { middle, distance ->
                val both = touchpad || fingers.values.all { view.contains(it, REACH * dp) }
                if (count == 2 || doing == Doing.Zooming || doing == Doing.Scrolling) landTwo(now, middle, distance, both)
                else landThree(now, fingers, both)
            }
            count < before -> liftOne(now)
            doing == Doing.Three -> slideThree(now, middle(fingers))
            count > 1 -> two(fingers) { middle, distance -> slideTwo(now, middle, distance) }
            finger != null -> slide(now, finger)
        }
    }

    /** The system took the gesture away. Nothing stays pressed. */
    fun cancel() {
        doing = if (count > 0) Doing.Waiting else Doing.Nothing
        pressed = false
        rolling = false
        out.release()
    }

    /** Call it for every picture the phone draws, as long as it returns true. */
    fun tick(now: Long): Boolean {
        val passed = (now - tickAt).coerceIn(0, 50).toFloat()
        tickAt = now
        pass(now)
        if (doing == Doing.Dragging && !touchpad) followDrag(now, passed)
        out.tick(now)
        return doing != Doing.Nothing || pressed || rolling || out.waiting
    }

    /**
     * What happens because time goes by. The phone may be too busy to draw at the right moment, and the next touch
     * must not mean anything else then.
     */
    private fun pass(now: Long) {
        if (doing == Doing.Nothing && pressed && now - tapAt >= DRAG_WAIT) drop()
        rest(now)
        if (doing == Doing.Held && leavesAt > 0) leaveHold(now, last)
        if (now - startAt >= THIRD) sweep(startAt + THIRD)
        if (rolling) glide(now)
    }

    private fun middle(fingers: Map<Int, Point>) = fingers.values.reduce(Point::plus) * (1f / fingers.size)

    private inline fun two(fingers: Map<Int, Point>, then: (Point, Float) -> Unit) {
        val (a, b) = fingers.values.take(2)
        then((a + b) * 0.5f, max((a - b).length, dp))
    }

    // One finger

    private fun land(now: Long, at: Point) {
        caught = rolling
        acted = false
        rolling = false
        again = pressed
        doing = Doing.Deciding
        begin(now, at)
    }

    private fun begin(now: Long, at: Point) {
        start = at
        startAt = now
        rests = at
        trail.clear()
        follow(now, at)
    }

    /** Returns how far the finger went since the last time. */
    private fun follow(now: Long, at: Point): Point {
        val way = if (trail.isEmpty()) Point(0f, 0f) else at - last
        last = at
        lastAt = now
        trail.addLast(now to at)
        while (now - trail.first().first > 100) trail.removeFirst()
        val (from, first) = trail.first()
        speed = (at - first) * (1f / max(now - from, 1))
        return way
    }

    private fun slide(now: Long, at: Point) {
        when (doing) {
            Doing.Deciding -> decide(now, at)
            Doing.Held -> leaveHold(now, at)
            Doing.Pointing -> point(now, at)
            Doing.Scrolling -> scroll(now, at)
            else -> {}
        }
    }

    private fun decide(now: Long, at: Point) {
        // A finger slips a little while it comes down. On the touchpad only what follows moves the pointer.
        val settled = touchpad && now - startAt > QUICK / 2
        val still = if (settled) (at - rests).length < SLIP * dp else (at - start).length < slip
        if (still) {
            if (!settled) rests = at
            return
        }
        when {
            again -> {
                doing = Doing.Dragging
                noticed(Did.Drag)
                drag(now, at)
            }
            touchpad -> {
                if (settled) last = rests
                startPointing(now, at)
            }
            else -> {
                if (view.contains(start)) out.move(now, view.pcX(start.x), view.pcY(start.y))
                startScroll(now, at, wider(at - start))
            }
        }
    }

    /** The finger rested and moves again. */
    private fun leaveHold(now: Long, at: Point) {
        val way = (at - rests).length
        last = at
        if (touchpad) {
            if (way < SLIP * dp) leavesAt = 0 else if (leavesAt == 0L) leavesAt = now
            if (way < slip && (leavesAt == 0L || now - leavesAt < LEAVING)) return
            last = rests
            return startPointing(now, at)
        }
        if (way < GRIP * slip) return
        aim()
        press(now)
        doing = Doing.Dragging
        noticed(Did.Drag)
        drag(now, at)
    }

    private fun lift(now: Long) {
        // Fingers that leave at the same moment.
        if (doing == Doing.Two || doing == Doing.Three || doing == Doing.Sweeping || doing == Doing.Zooming) liftOne(now)
        val quick = now - startAt < QUICK && (last - start).length < slip
        when (doing) {
            Doing.Deciding -> tap(now)
            Doing.Held -> if (!touchpad || now - startAt < feel.hold + RESTS) perform(now, Gesture.Hold)
            Doing.Pointing -> if (quick) tap(now)
            Doing.Scrolling -> roll(now)
            Doing.Dragging -> drop()
            else -> {}
        }
        doing = Doing.Nothing
        endZoom(now)
    }

    private fun tap(now: Long) {
        if (caught) return
        if (again) {
            // The button is still down from the first tap.
            drop()
            out.click(Button.Left)
            tapAt = now
            noticed(Did.DoubleClick)
            return tapped(now)
        }
        if (rightNext) return rightClick(now)
        var twice = false
        if (touchpad) {
            clickX = pointerX
            clickY = pointerY
        } else if (startAt - tapAt > SAME_PLACE || (start - tap).length > NEAR * dp) {
            if (!view.contains(start, REACH * dp)) return
            aim()
        } else twice = true
        press(now)
        // Holding is for dragging there, so nobody waits for the click.
        if (!touchpad) {
            pressed = false
            out.press(Button.Left, false)
        }
        noticed(if (twice) Did.DoubleClick else Did.Click)
        tapped(now)
    }

    private fun perform(now: Long, gesture: Gesture) {
        acted = true
        pairAt = now
        when (val action = actions[gesture] ?: Action.Nothing) {
            Action.RightClick -> rightClick(now)
            Action.MiddleClick -> click(now, Button.Middle, Did.MiddleClick)
            Action.DoubleClick -> if (click(now, Button.Left, Did.DoubleClick)) out.click(Button.Left)
            Action.Nothing, Action.Sideways -> {}
            else -> act(action)
        }
    }

    /** The next click is where the finger came down. */
    private fun aim() {
        clickX = view.pcX(start.x)
        clickY = view.pcY(start.y)
        tap = start
    }

    private fun press(now: Long) {
        if (!touchpad) out.move(now, clickX, clickY)
        clicked = true
        pressed = true
        tapAt = now
        out.press(Button.Left, true)
    }

    private fun rightClick(now: Long) {
        if (!touchpad && !view.contains(start, REACH * dp)) return
        rightNext = false
        click(now, Button.Right, Did.RightClick)
    }

    /** With more than one finger it is in the middle between them. Returns false beside the picture. */
    private fun click(now: Long, button: Button, did: Did): Boolean {
        if (!touchpad) {
            if (!view.contains(start, REACH * dp)) return false
            out.move(now, view.pcX(start.x), view.pcY(start.y))
        }
        out.click(button)
        noticed(did)
        return true
    }

    private fun drop() {
        pressed = false
        if (doing == Doing.Dragging) {
            doing = Doing.Waiting
            tapAt = Long.MIN_VALUE / 2
        }
        out.press(Button.Left, false)
    }

    /** Looks whether the finger has rested long enough. */
    private fun rest(now: Long) {
        // One that only stopped the page from rolling on may scroll next.
        if (doing != Doing.Deciding || now - startAt < feel.hold || caught) return
        if (again) {
            doing = Doing.Dragging
            noticed(Did.Drag)
            return buzz()
        }
        // Beside the picture there is nothing to click on.
        doing = if (touchpad || view.contains(start, REACH * dp)) Doing.Held else Doing.Waiting
        leavesAt = 0
        // On the picture it may still become a drag, whatever holding does.
        if (doing == Doing.Held && (!touchpad || actions[Gesture.Hold] != Action.Nothing)) buzz()
    }

    private fun startPointing(now: Long, at: Point) {
        doing = Doing.Pointing
        noticed(Did.Pointer)
        point(now, at)
    }

    private fun point(now: Long, at: Point) {
        val way = follow(now, at)
        follows = true
        // Fast movements go further, slow ones are exact.
        val gain = feel.pointer * if (feel.faster) 1 + (speed.length / dp / 0.8f).coerceAtMost(1.5f) else 1f
        out.nudge(now, way * (gain / view.scale))
    }

    private fun drag(now: Long, at: Point) {
        if (touchpad) return point(now, at)
        last = at
        out.move(now, view.pcX(at.x), view.pcY(at.y))
    }

    /** A drag to the edge of the phone's screen brings the rest of the picture into view. */
    private fun followDrag(now: Long, passed: Float) {
        val over = view.outside(last, BORDER * dp) * (-passed / 150)
        if (over.length > 0 && view.pan(over.x, over.y)) {
            moved()
            drag(now, last)
        }
    }

    // Scrolling with one finger on the picture, or with two if there is nothing to move

    private fun wider(way: Point) = abs(way.x) > abs(way.y)

    private fun startScroll(now: Long, at: Point, sideways: Boolean) {
        noticed(Did.Scroll)
        this.sideways = sideways
        doing = Doing.Scrolling
        trail.clear()
        follow(now, at)
    }

    private fun scroll(now: Long, at: Point) = turn(now, follow(now, at))

    /** Turns the wheel so far that the content follows the finger. */
    private fun turn(now: Long, way: Point) {
        val enlarged = max(1f, view.pcHeight / 1080f)
        val units = 120 / (NOTCH * enlarged * view.scale) * if (feel.reversed) -feel.scroll else feel.scroll
        out.wheel(now, if (sideways) Point(-way.x * units, 0f) else Point(0f, way.y * units))
    }

    private fun roll(now: Long) {
        rolling = now - lastAt < 60 && speed.length > 0.25f * dp
        if (speed.length > FASTEST * dp) speed *= FASTEST * dp / speed.length
        rollAt = now
    }

    /** The page rolls on and gets slower. It gets as far with few pictures as with many. */
    private fun glide(now: Long) {
        if (now <= rollAt) return
        val slower = exp(-(now - rollAt) / ROLL)
        rollAt = now
        turn(now, speed * (ROLL * (1 - slower)))
        speed *= slower
        rolling = speed.length > 0.04f * dp
    }

    // Two fingers

    /** `both`: none of them is beside the picture. */
    private fun landTwo(now: Long, middle: Point, distance: Float, both: Boolean) {
        swiped = null
        fresh = both && count == 2 && (doing == Doing.Deciding || doing == Doing.Pointing)
        // Fingers that did something else before go on, but do not click.
        if (!both || doing != Doing.Deciding && doing != Doing.Pointing && doing != Doing.Two) caught = true
        rolling = false
        if (pressed) drop()
        gap = distance
        pinching = false
        doing = Doing.Two
        begin(now, middle)
    }

    private fun slideTwo(now: Long, middle: Point, distance: Float) {
        when (doing) {
            Doing.Two, Doing.Sweeping -> {
                if (swiped != null) return
                val whole = middle - start
                val way = whole.length
                val spread = abs(distance - gap)
                // Two fingers never come down and leave at the same moment, so a short touch slips more than one finger.
                val still = max(SLOP, feel.slip) * if (now - startAt < QUICK) 2 else 1
                if (max(way, spread) < still * dp) return
                if (spread <= way && (touchpad || !view.hides)) {
                    val aside = if (whole.x < 0) Gesture.TwoLeft else Gesture.TwoRight
                    val scrolls = actions[aside] == Action.Sideways
                    if (wider(whole) && !scrolls) {
                        doing = Doing.Sweeping
                        if (abs(whole.x) < SWIPE * dp) return
                        if (abs(whole.x) > ASIDE * abs(whole.y)) {
                            swiped = aside
                            return if (now - startAt >= THIRD) sweep(now) else {}
                        }
                    }
                    if (!touchpad && view.contains(start)) out.move(now, view.pcX(start.x), view.pcY(start.y))
                    return startScroll(now, middle, wider(whole) && scrolls)
                }
                // The place that was between the fingers at the beginning stays there.
                held = view.part(start)
                zoom(middle, distance)
            }
            Doing.Scrolling -> scroll(now, middle)
            Doing.Zooming -> zoom(middle, distance)
            else -> {}
        }
    }

    /** Once, however far they go on. */
    private fun sweep(now: Long) {
        val gesture = swiped ?: return
        if (doing != Doing.Sweeping) return
        doing = Doing.Waiting
        pairAt = now
        if (fresh) perform(now, gesture)
    }

    /** The place of the PC between the fingers stays between them. Where the pointer is does not matter. */
    private fun zoom(middle: Point, distance: Float) {
        if (doing != Doing.Zooming) noticed(Did.Move)
        doing = Doing.Zooming
        zoomed = true
        follows = false
        if (!pinching && abs(distance - gap) > SLOP * dp) {
            pinching = true
            gap = distance
            noticed(Did.Zoom)
        }
        view.zoom(if (pinching) distance / gap else 1f, held, middle)
        if (pinching) gap = distance
        // Whoever only moves the picture beyond its edge and comes back expects it to follow at once.
        else if (view.enlarged) held = view.part(middle)
        last = middle
        moved()
    }

    /** Whoever has zoomed in to another place goes on with the pointer there. The picture stays where it is. */
    private fun endZoom(now: Long) {
        if (!zoomed) return
        zoomed = false
        val at = Point(view.xOf(pointerX), view.yOf(pointerY))
        if (!touchpad || view.width <= 0 || view.outside(at, 0f).length < 1f) return
        val near = at - view.outside(at, MARGIN * dp)
        pointerX = view.pcX(near.x)
        pointerY = view.pcY(near.y)
        out.move(now, pointerX, pointerY)
    }

    // Three fingers

    /** `all`: none of them is beside the picture. */
    private fun landThree(now: Long, fingers: Map<Int, Point>, all: Boolean) {
        val early = doing == Doing.Deciding || doing == Doing.Two || doing == Doing.Sweeping
        val meant = count == 3 && all && early && (doing == Doing.Deciding || fresh) && now - startAt < THIRD
        doing = if (meant) Doing.Three else Doing.Waiting
        // The rest of the hand may follow.
        if (!meant) pairAt = now
        if (pressed) drop()
        begin(now, middle(fingers))
    }

    private fun slideThree(now: Long, middle: Point) {
        last = middle
        val way = middle - start
        if (way.length < SWIPE * dp) return
        doing = Doing.Waiting
        perform(now, when {
            abs(way.x) > abs(way.y) -> if (way.x < 0) Gesture.Left else Gesture.Right
            else -> if (way.y < 0) Gesture.Up else Gesture.Down
        })
    }

    private fun liftOne(now: Long) {
        if (doing == Doing.Scrolling || doing == Doing.Zooming) pairAt = now
        when (doing) {
            Doing.Two -> if (now - startAt < PAIR_TAP && !caught) perform(now, Gesture.TwoTap)
            Doing.Sweeping -> sweep(now)
            // A tap that only stopped the page from rolling on is none, but a swipe is meant.
            Doing.Three -> if (!caught && now - startAt < PAIR_TAP && (last - start).length < 2 * max(SLOP * dp, slip)) perform(now, Gesture.ThreeTap)
            Doing.Scrolling -> roll(now)
            // Almost the whole picture is meant to be the whole picture.
            Doing.Zooming -> if (view.zoom < 1.06f) {
                view.zoom(0f, last.x, last.y)
                moved()
            }
            else -> {}
        }
        doing = Doing.Waiting
    }
}
