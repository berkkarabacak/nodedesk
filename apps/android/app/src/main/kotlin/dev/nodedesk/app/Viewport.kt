package dev.nodedesk.app

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

const val MAX_ZOOM = 6f

/** Pointers with fewer pixels than this are small on purpose, such as the dot of a pencil. */
private const val DOT = 16

/** A rectangle in pixels of the phone. */
data class Box(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width get() = right - left
    val height get() = bottom - top
    fun meets(other: Box) = left < other.right && other.left < right && top < other.bottom && other.top < bottom
}

/** Where the picture of the PC lies on the phone. */
class Viewport {
    /** The size at which the whole picture fits. */
    var width = 0f
        private set
    var height = 0f
        private set
    var zoom = 1f
        private set
    var left = 0f
        private set
    var top = 0f
        private set

    /** The size of the PC's screen in its own pixels. */
    var pcWidth = 0
        private set
    var pcHeight = 0
        private set

    /** Width divided by height of the picture. 0 until there is one. */
    private var shape = 0f

    /** How large a pixel of the PC is on the phone. */
    val scale get() = if (pcWidth > 0 && width > 0) width * zoom / pcWidth else 1f

    /** The part of the phone's screen without the camera. */
    private var whole = Box(0f, 0f, 0f, 0f)

    /** What the keyboard leaves of it. */
    private var open = whole

    /**
     * How large a pixel of the pointer is on the phone, if its longer side has this many. That side gets `size`, or
     * what it has in the whole picture if that is more. Zooming in does not enlarge it any further. If it is not
     * `steady` it may also be smaller, as the picture has it.
     */
    fun pointer(longer: Int, size: Float, steady: Boolean): Float {
        val most = max(scale / zoom, size / max(longer, DOT))
        return if (steady) most else min(scale, most)
    }

    fun screen(width: Int, height: Int) {
        pcWidth = width
        pcHeight = height
    }

    fun picture(width: Int, height: Int) {
        val new = width.toFloat() / height
        // Another quality changes the size, but the shape only by rounding.
        if (abs(new / shape - 1) < 0.01f) return
        shape = new
        zoom = 1f
        fit()
    }

    fun room(whole: Box, open: Box) {
        val turned = whole != this.whole
        val middleX = pcX(this.open.left + this.open.width / 2)
        val middleY = pcY(this.open.top + this.open.height / 2)
        this.whole = whole
        this.open = open
        if (!turned) return settle()
        // What was in the middle stays there when the phone is turned.
        fit()
        pan(open.left + open.width / 2 - xOf(middleX), open.top + open.height / 2 - yOf(middleY))
    }

    /** Zooms around a place on the phone's screen. */
    fun zoom(by: Float, x: Float, y: Float) {
        val new = (zoom * by).coerceIn(1f, MAX_ZOOM)
        left = x - (x - left) * new / zoom
        top = y - (y - top) * new / zoom
        zoom = new
        settle()
    }

    /** Returns false if the picture cannot move any further. */
    fun pan(dx: Float, dy: Float): Boolean {
        val before = Point(left, top)
        left += dx
        top += dy
        settle()
        return before != Point(left, top)
    }

    /** Moves the picture as little as possible until this place on the PC's screen can be seen. */
    fun reveal(x: Int, y: Int, margin: Float): Boolean {
        val over = outside(Point(xOf(x), yOf(y)), margin)
        return pan(-over.x, -over.y)
    }

    /** How far this place is away from the comfortable part of the phone's screen. */
    fun outside(at: Point, margin: Float) =
        Point(at.x - inside(at.x, open.left, open.right, margin), at.y - inside(at.y, open.top, open.bottom, margin))

    fun xOf(pc: Int) = left + width * zoom * pc / EDGE
    fun yOf(pc: Int) = top + height * zoom * pc / EDGE
    fun pcX(x: Float) = place(x - left, width * zoom)
    fun pcY(y: Float) = place(y - top, height * zoom)

    /** `slack` helps fingers to hit the edge of the picture. */
    fun contains(at: Point, slack: Float = 0f) =
        width > 0 && at.x in left - slack..left + width * zoom + slack && at.y in top - slack..top + height * zoom + slack

    private fun place(at: Float, size: Float) = if (size > 0) (at / size * EDGE).roundToInt().coerceIn(0, EDGE) else 0

    private fun fit() {
        if (shape <= 0) return
        height = min(whole.height, whole.width / shape).coerceAtLeast(0f)
        width = height * shape
        settle()
    }

    private fun settle() {
        left = along(left, width * zoom, open.left, open.right)
        top = along(top, height * zoom, open.top, open.bottom)
    }

    /** In the middle if there is room, otherwise without a gap at either end. */
    private fun along(start: Float, size: Float, from: Float, to: Float) =
        if (size <= to - from) (from + to - size) / 2 else start.coerceIn(to - size, from)

    private fun inside(at: Float, from: Float, to: Float, margin: Float): Float {
        val edge = min(margin, abs(to - from) / 3)
        return at.coerceIn(from + edge, maxOf(from + edge, to - edge))
    }
}
