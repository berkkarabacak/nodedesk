package dev.nodedesk.app

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

const val MAX_ZOOM = 6f

/** Pointers with fewer pixels than this are small on purpose, such as the dot of a pencil. */
private const val DOT = 16

/** A line of text is hardly higher than twice this, and so much of it is what a person looks at while typing. In dp. */
private const val LINE = 20
private const val LOOKED_AT = 80

/** A rectangle in pixels of the phone. */
data class Box(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width get() = right - left
    val height get() = bottom - top
    fun meets(other: Box) = left < other.right && other.left < right && top < other.bottom && other.top < bottom

    /** The smallest one that both of them are in. */
    fun with(other: Box) = Box(minOf(left, other.left), minOf(top, other.top), maxOf(right, other.right), maxOf(bottom, other.bottom))
    fun moved(x: Float, y: Float) = Box(left + x, top + y, right + x, bottom + y)
}

/** What was in the middle of the phone's screen, as a place on the PC's, and how large it was. */
data class Place(val zoom: Float, val x: Int, val y: Int)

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

    /** The person has zoomed in. */
    val enlarged get() = zoom > 1.01f

    /** Some of the picture cannot be seen, so there is something to move. */
    val hides get() = width * zoom > open.width + 1 || height * zoom > open.height + 1

    /** How much is free below the picture, in pixels. */
    val below get() = if (width > 0) open.bottom - top - height * zoom else 0f

    /** The zoom that leaves nothing of the phone's screen black. */
    private val full get() = if (width > 0 && height > 0) max(whole.width / width, whole.height / height).coerceIn(1f, MAX_ZOOM) else 1f

    /** Every new picture begins like this: it fills the phone's screen, or all of it can be seen. */
    var fills = false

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

    /** Returns whether it is really another picture. */
    fun picture(width: Int, height: Int): Boolean {
        val new = width.toFloat() / height
        // Another quality changes the size, but the shape only by rounding.
        if (abs(new / shape - 1) < 0.01f) return false
        shape = new
        zoom = 1f
        fit()
        if (fills) fill()
        return true
    }

    /** Fills the phone's screen. What is at this place of it stays there as well as it can. */
    fun fill(x: Float = open.left + open.width / 2, y: Float = open.top + open.height / 2) = zoom(full / zoom, x, y)

    fun whole() = zoom(0f, 0f, 0f)

    /** `null` as long as there is nothing to see. */
    val place get() = if (width > 0) Place(zoom, pcX(open.left + open.width / 2), pcY(open.top + open.height / 2)) else null

    /** Shows the same again, as well as it can: the phone may have been turned meanwhile. Returns false if there is nothing to show yet. */
    fun back(place: Place): Boolean {
        if (width <= 0) return false
        zoom = place.zoom.coerceIn(1f, MAX_ZOOM)
        left = open.left + open.width / 2 - width * zoom * place.x / EDGE
        top = open.top + open.height / 2 - height * zoom * place.y / EDGE
        settle()
        return true
    }

    fun room(whole: Box, open: Box) {
        val turned = whole != this.whole
        // In some positions of the phone the whole picture fills it anyway.
        val filled = if (full > 1.01f) abs(zoom / full - 1) < 0.01f else fills && !enlarged
        val middleX = pcX(this.open.left + this.open.width / 2)
        val middleY = pcY(this.open.top + this.open.height / 2)
        this.whole = whole
        this.open = open
        if (!turned) return settle()
        // What was in the middle stays there when the phone is turned.
        fit()
        if (filled) zoom = full
        pan(open.left + open.width / 2 - xOf(middleX), open.top + open.height / 2 - yOf(middleY))
    }

    /** Zooms around a place on the phone's screen. */
    fun zoom(by: Float, x: Float, y: Float) = zoom(by, part(Point(x, y)), Point(x, y))

    /** Zooms and moves the picture so that this [part] of it comes to lie `at` a place on the phone's screen. */
    fun zoom(by: Float, part: Point, at: Point) {
        zoom = (zoom * by).coerceIn(1f, MAX_ZOOM)
        left = at.x - part.x * width * zoom
        top = at.y - part.y * height * zoom
        settle()
    }

    /** What part of the picture is at this place, from 0 to 1 in both directions. */
    fun part(at: Point) = if (width > 0 && height > 0) Point((at.x - left) / (width * zoom), (at.y - top) / (height * zoom)) else Point(0f, 0f)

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

    /**
     * Shows all of this part if it fits with some `space` around it. If it is too wide or too high, the place in it
     * that was tapped counts instead, `margin` away from the edges: a page of text has its own way to show the line
     * that is written.
     */
    fun reveal(area: Area, x: Int, y: Int, space: Float, margin: Float): Boolean {
        val part = Box(xOf(area.left) - space, yOf(area.top) - space, xOf(area.right) + space, yOf(area.bottom) + space)
        val over = outside(Point(xOf(x), yOf(y)), margin)
        return pan(
            if (part.width > open.width) -over.x else part.left.coerceAtMost(open.right - part.width).coerceAtLeast(open.left) - part.left,
            if (part.height > open.height) -over.y else part.top.coerceAtMost(open.bottom - part.height).coerceAtLeast(open.top) - part.top,
        )
    }

    /**
     * Where the person types on the phone's screen: the whole field with some `space` around it, if the PC knows it, then
     * the line that was tapped, and at last only that place. A page of text can fill the phone, so not all of it can always
     * stay free.
     */
    fun typed(area: Area?, x: Int, y: Int, space: Float, dp: Float): List<Box> {
        val at = Point(xOf(x), yOf(y))
        val field = area?.let { Box(xOf(it.left) - space, yOf(it.top) - space, xOf(it.right) + space, yOf(it.bottom) + space) }
        fun line(from: Float, to: Float) = Box(from, at.y - LINE * dp, to, at.y + LINE * dp)
        return listOfNotNull(field, line(field?.left ?: open.left, field?.right ?: open.right), line(at.x - LOOKED_AT * dp, at.x + LOOKED_AT * dp))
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
        left = along(left, width, open.left, open.right)
        top = along(top, height, open.top, open.bottom)
    }

    /**
     * Without a gap at either end if there is more than fits. Otherwise in the middle, but not exactly: what was between
     * the fingers when they spread stays there. The further the person zooms out, the nearer it is to the middle.
     */
    private fun along(start: Float, least: Float, from: Float, to: Float): Float {
        val size = least * zoom
        if (size > to - from) return start.coerceIn(to - size, from)
        val spare = (to - from - size) / 2
        val way = min(spare, (size - least) / 2).coerceAtLeast(0f)
        return start.coerceIn(from + spare - way, from + spare + way)
    }

    private fun inside(at: Float, from: Float, to: Float, margin: Float): Float {
        val edge = min(margin, abs(to - from) / 3)
        return at.coerceIn(from + edge, maxOf(from + edge, to - edge))
    }
}
