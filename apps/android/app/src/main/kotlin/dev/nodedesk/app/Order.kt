package dev.nodedesk.app

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** Two taps at the same place within this time, in milliseconds, mean the same button. */
private const val AGAIN = 600L

/**
 * The rows of what can be chosen and moved, while their page is open. The chosen ones begin at the top. After that a
 * row only leaves its place when the person moves it, so a second tap does not hit something else.
 */
class Order<T : Any>(chosen: List<T>, all: Collection<T>) {
    var rows by mutableStateOf((chosen + all).distinct())
        private set

    /** This one was moved a moment ago. */
    var moved by mutableStateOf<T?>(null)
        private set

    /** What was moved last, the row that came under the finger then, which way it went, and when. */
    private var last: T? = null
    private var under: T? = null
    private var way = 0
    private var at = 0L

    /** Moves one past the next [chosen] one, up or down. Returns the chosen ones in their new order. */
    fun move(one: T, by: Int, chosen: Collection<T>, now: Long): List<T> {
        val place = rows.indexOf(one)
        val meant = if (by == way && again(one, now)) last ?: one else one
        val on = rows.filter { it in chosen }
        val next = on.getOrNull(on.indexOf(meant) + by)
        if (meant in on && next != null) {
            val to = rows.indexOf(next)
            rows = rows.toMutableList().apply {
                remove(meant)
                add(to, meant)
            }
        }
        moved = meant
        last = meant
        under = rows.getOrNull(place)
        way = by
        at = now
        return rows.filter { it in chosen }
    }

    /** The person has just tapped there, when another row was at this place. */
    private fun again(one: T, now: Long) = one == under && now - at < AGAIN

    /** Whoever moved it has seen where it went. */
    fun settle() {
        moved = null
    }

    /** Returns the chosen ones in the order of the rows. */
    fun turn(one: T, on: Boolean, chosen: Collection<T>, now: Long) =
        if (again(one, now)) move(one, way, chosen, now) else rows.filter { if (it == one) on else it in chosen }
}
