package dev.nodedesk.app

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

// Finds the place for the round button and the shortcuts beside it. It knows nothing of Android.

/** So much is free between two of the buttons, in dp. */
const val BETWEEN = 8

/**
 * The shapes of the group, the best first: along the edge of the phone, a block, and a line to the middle. Each
 * shortcut is so many steps away from the round button, first to the middle and then up or down.
 */
private val SHAPES = listOf(
    listOf(0 to 1, 0 to 2, 0 to 3, 0 to 4, 0 to 5),
    listOf(0 to 1, 1 to 0, 1 to 1, 0 to 2, 1 to 2),
    listOf(1 to 0, 2 to 0, 3 to 0, 4 to 0, 5 to 0),
)

/** Where the round button and the shortcuts are. */
data class Cluster(val round: Box, val shortcuts: List<Box>) {
    val all get() = shortcuts + round
    val hull get() = all.reduce(Box::with)
    fun moved(x: Float, y: Float) = Cluster(round.moved(x, y), shortcuts.map { it.moved(x, y) })

    /** The same group with the middle of the round button at this place, or as near to it as the room allows. */
    fun taken(x: Float, y: Float, width: Float, height: Float): Cluster {
        val hull = hull
        return moved(
            max(-hull.left, min(x - (round.left + round.right) / 2, width - hull.right)), max(-hull.top, min(y - (round.top + round.bottom) / 2, height - hull.bottom)),
        )
    }
}

/**
 * What the person wants, in pixels. The room is [width] times [height] and begins at 0. The round button is [round]
 * large, on the [right] side or on the left, and [down] says how far down, from 0 to 1. It has [count] shortcuts.
 */
data class Wanted(val width: Float, val height: Float, val round: Float, val dp: Float, val count: Int, val right: Boolean, val down: Float)

/** The group in the room, with nothing of it on what is [taken]. */
fun cluster(want: Wanted, taken: List<Box>): Cluster? = best(want, listOf(taken))

/**
 * The best group with everything that is wanted. Of [taken] it is the first one that leaves room for all of it. Without
 * enough room the last shortcut is left out. If there is no place for the round button either, a large one becomes as
 * small as the shortcuts, and `null` means that this does not help.
 */
private fun best(want: Wanted, taken: List<List<Box>>): Cluster? {
    for (count in want.count downTo 0) for (some in taken) place(want, count, some)?.let { return it }
    val small = BUTTON * want.dp
    return if (want.round > small) best(want.copy(round = small), taken) else null
}

/**
 * The group with exactly [count] shortcuts. They lead away from the nearest end of the edge. The round button only moves
 * as far as it has to. Without enough room another shape is tried, and then the other side of the phone.
 */
private fun place(want: Wanted, count: Int, taken: List<Box>): Cluster? {
    val (width, height, round, dp) = want
    val small = BUTTON * dp
    val gap = BETWEEN * dp
    fun way(steps: Int) = if (steps == 0) 0f else (max(round, small) + small) / 2 + gap + (steps - 1) * (small + gap)
    fun button(x: Float, y: Float, size: Float) = Box(x - size / 2, y - size / 2, x + size / 2, y + size / 2)
    val home = round / 2 + want.down * (height - round)
    val higher = home > height / 2
    for (right in listOf(want.right, !want.right)) for (shape in SHAPES) {
        val best = listOf(higher, !higher).flatMap { up ->
            val form = Cluster(
                button(0f, 0f, round),
                shape.take(count).map { (aside, along) -> button(if (right) -way(aside) else way(aside), if (up) -way(along) else way(along), small) },
            )
            val hull = form.hull
            val heights = -hull.top..height - hull.bottom
            if (hull.width > width || heights.isEmpty()) return@flatMap emptyList()
            // It stays where it is, or goes right above or below something. One pixel more, because numbers are rounded.
            (taken.flatMap { listOf(it.top - hull.bottom - 1, it.bottom - hull.top + 1) } + home.coerceIn(heights)).filter { it in heights }
                .map { it to form.moved(if (right) width - hull.right else -hull.left, it) }
        }.filter { (_, group) -> group.all.none { mine -> taken.any(mine::meets) } }.minByOrNull { (y) -> abs(y - home) }
        if (best != null) return best.second
    }
    return null
}

/**
 * The same, with the small [sign] of the microphone and what is [typed] into kept free. Of the latter it is the first one
 * that leaves room, see [Viewport.typed]. Less of the field stays free before a shortcut is left out: whoever types needs
 * them too. In a very small window everything disappears while somebody types.
 */
fun cluster(want: Wanted, sign: Box?, typed: List<Box>): Cluster? =
    if (typed.isEmpty()) cluster(want, listOfNotNull(sign)) ?: cluster(want, emptyList())
    else best(want, typed.map { listOfNotNull(sign, it) })
