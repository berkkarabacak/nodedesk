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

/** A finger that moved this far no longer taps. */
private const val SLOP = 8f

/** The least movement of a finger on the touchpad. */
private const val SLIP = 1.5f

/** Two taps this close to each other mean the same place. */
private const val NEAR = 24f

/** This close to the picture still counts as its edge. */
private const val REACH = 16f

/** A drag moves the picture when it comes this close to the edge of the phone's screen. */
private const val BORDER = 40f

/** After a tap the button stays down this long, because a drag may follow. */
private const val DRAG_WAIT = 220

/** Within this time a second tap hits exactly the place of the first, which makes it a double click. */
private const val SAME_PLACE = 450

/** A touch this short is a tap, even if it moved the pointer a little. */
private const val QUICK = 250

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
    /** How long a finger rests for a right click, in milliseconds. */
    private val hold: Long,
    private val buzz: () -> Unit,
    /** The picture was moved or zoomed. */
    private val moved: () -> Unit,
) {
    /** The phone is a touchpad for the pointer. Otherwise the fingers touch the picture itself. */
    var touchpad = false

    /** Where the PC's pointer is, 0 to [EDGE]. */
    var pointerX = 0
        private set
    var pointerY = 0
        private set

    private enum class Doing {
        Nothing,

        /** One finger is down and may tap, rest or move. */
        Deciding,

        /** The finger moves the pointer of the PC. */
        Pointing,
        Scrolling,
        Dragging,

        /** Two fingers are down on the touchpad and may tap, scroll or zoom. */
        Two,
        Zooming,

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

    /** The distance of two fingers. */
    private var gap = 1f
    private var pinching = false

    /** When two fingers last moved something. */
    private var pairAt = Long.MIN_VALUE / 2

    /** The left button is down since the last tap. */
    private var pressed = false
    private var tap = start
    private var tapAt = Long.MIN_VALUE / 2

    /** Where on the PC the last click was, 0 to [EDGE]. Before the first one it is where the pointer is. */
    var clickX = 0
        private set
    var clickY = 0
        private set
    private var clicked = false

    /** This finger came down right after a tap. */
    private var again = false

    /** Where the finger was in the last moments. */
    private val trail = ArrayDeque<Pair<Long, Point>>()
    private var sideways = false

    /** In pixels per millisecond. */
    private var speed = start
    private var rolling = false

    /** This finger came down to stop the momentum. */
    private var caught = false
    private var tickAt = 0L

    /** The PC's pointer is here now. */
    fun pointer(x: Int, y: Int) {
        pointerX = x
        pointerY = y
        if (clicked) return
        clickX = x
        clickY = y
    }

    /** All fingers that are down now. Call it whenever one of them changes. */
    fun touch(now: Long, all: Map<Int, Point>) {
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
        val finger = fingers[main]
        when {
            count == 0 -> lift(now)
            before == 0 -> fingers.entries.first().let { main = it.key; land(now, it.value) }
            doing == Doing.Dragging -> if (finger != null) drag(now, finger) else drop()
            count > before -> two(fingers) { middle, distance -> landTwo(now, middle, distance) }
            count < before -> liftOne(now)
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
        if (doing == Doing.Deciding && now - startAt >= hold && (again || !touchpad)) rest(now)
        if (doing == Doing.Nothing && pressed && now - tapAt >= DRAG_WAIT) drop()
        if (doing == Doing.Dragging && !touchpad) followDrag(now, passed)
        if (rolling) {
            turn(now, speed * passed)
            speed *= exp(-passed / ROLL)
            rolling = speed.length > 0.04f * dp
        }
        out.tick(now)
        return doing != Doing.Nothing || pressed || rolling || out.waiting
    }

    private inline fun two(fingers: Map<Int, Point>, then: (Point, Float) -> Unit) {
        val (a, b) = fingers.values.take(2)
        then((a + b) * 0.5f, max((a - b).length, dp))
    }

    // One finger

    private fun land(now: Long, at: Point) {
        caught = rolling
        rolling = false
        again = pressed && (touchpad || (at - tap).length < NEAR * dp)
        if (pressed && !again) drop()
        doing = Doing.Deciding
        begin(now, at)
    }

    private fun begin(now: Long, at: Point) {
        start = at
        startAt = now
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
            Doing.Pointing -> point(now, at)
            Doing.Scrolling -> scroll(now, at)
            else -> {}
        }
    }

    private fun decide(now: Long, at: Point) {
        val way = (at - start).length
        // A short touch may slip a little without moving the pointer.
        val still = if (touchpad && now - startAt > QUICK / 2) SLIP else SLOP
        if (way < still * dp) return
        when {
            again -> {
                doing = Doing.Dragging
                drag(now, at)
            }
            touchpad -> {
                doing = Doing.Pointing
                point(now, at)
            }
            else -> {
                if (view.contains(start)) out.move(now, view.pcX(start.x), view.pcY(start.y))
                startScroll(now, at)
            }
        }
    }

    private fun lift(now: Long) {
        val quick = now - startAt < QUICK && (last - start).length < SLOP * dp
        when (doing) {
            Doing.Deciding -> if (now - startAt < hold) tap(now) else if (!touchpad) rest(now)
            Doing.Pointing -> if (quick) tap(now)
            Doing.Scrolling -> roll(now)
            Doing.Dragging -> drop()
            else -> {}
        }
        doing = Doing.Nothing
    }

    private fun tap(now: Long) {
        if (caught) return
        if (again) {
            // The button is still down from the first tap.
            drop()
            out.click(Button.Left)
            tapAt = now
            return
        }
        if (touchpad) {
            clickX = pointerX
            clickY = pointerY
        } else {
            if (now - tapAt > SAME_PLACE || (start - tap).length > NEAR * dp) {
                if (!view.contains(start, REACH * dp)) return
                clickX = view.pcX(start.x)
                clickY = view.pcY(start.y)
                tap = start
            }
            out.move(now, clickX, clickY)
        }
        clicked = true
        pressed = true
        tapAt = now
        out.press(Button.Left, true)
    }

    private fun drop() {
        pressed = false
        if (doing == Doing.Dragging) {
            doing = Doing.Waiting
            tapAt = Long.MIN_VALUE / 2
        }
        out.press(Button.Left, false)
    }

    private fun rest(now: Long) {
        // It only stopped the page from rolling on, and may scroll next.
        if (caught) return
        if (again) {
            doing = Doing.Dragging
            return buzz()
        }
        doing = Doing.Waiting
        if (!view.contains(start, REACH * dp)) return
        buzz()
        out.move(now, view.pcX(start.x), view.pcY(start.y))
        out.click(Button.Right)
    }

    private fun point(now: Long, at: Point) {
        val way = follow(now, at)
        // Fast movements go further, slow ones are exact.
        val gain = 1 + (speed.length / dp / 0.8f).coerceAtMost(1.5f)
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

    // Scrolling with one finger on the picture or two on the touchpad

    private fun startScroll(now: Long, at: Point) {
        val way = at - start
        sideways = abs(way.x) > abs(way.y)
        doing = Doing.Scrolling
        trail.clear()
        follow(now, at)
    }

    private fun scroll(now: Long, at: Point) = turn(now, follow(now, at))

    /** Turns the wheel so far that the content follows the finger. */
    private fun turn(now: Long, way: Point) {
        val enlarged = max(1f, view.pcHeight / 1080f)
        val units = 120 / (NOTCH * enlarged * view.scale)
        out.wheel(now, if (sideways) Point(-way.x * units, 0f) else Point(0f, way.y * units))
    }

    private fun roll(now: Long) {
        rolling = now - lastAt < 60 && speed.length > 0.25f * dp
        if (speed.length > FASTEST * dp) speed *= FASTEST * dp / speed.length
        tickAt = now
    }

    // Two fingers

    private fun landTwo(now: Long, middle: Point, distance: Float) {
        // One of two fingers is back. It goes on, but does not click.
        if (doing == Doing.Waiting) caught = true
        rolling = false
        if (pressed) drop()
        gap = distance
        pinching = false
        doing = if (touchpad) Doing.Two else Doing.Zooming
        begin(now, middle)
    }

    private fun slideTwo(now: Long, middle: Point, distance: Float) {
        when (doing) {
            Doing.Two -> {
                val way = (middle - start).length
                val spread = abs(distance - gap)
                if (max(way, spread) < SLOP * dp) return
                if (spread > way) zoom(middle, distance) else startScroll(now, middle)
            }
            Doing.Scrolling -> scroll(now, middle)
            Doing.Zooming -> zoom(middle, distance)
            else -> {}
        }
    }

    private fun zoom(middle: Point, distance: Float) {
        doing = Doing.Zooming
        if (!pinching && abs(distance - gap) > SLOP * dp) {
            pinching = true
            gap = distance
        }
        val by = if (pinching) distance / gap else 1f
        if (pinching) gap = distance
        if (touchpad) {
            view.zoom(by, view.xOf(pointerX), view.yOf(pointerY))
        } else {
            view.pan(middle.x - last.x, middle.y - last.y)
            view.zoom(by, middle.x, middle.y)
        }
        last = middle
        moved()
    }

    private fun liftOne(now: Long) {
        val far = pinching || (last - start).length > SLOP * dp
        if (doing == Doing.Scrolling || doing == Doing.Zooming && far) pairAt = now
        when (doing) {
            Doing.Two -> if (now - startAt < QUICK && !caught) out.click(Button.Right)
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
