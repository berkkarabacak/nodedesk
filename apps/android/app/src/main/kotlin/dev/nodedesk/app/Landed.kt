package dev.nodedesk.app

/**
 * The fingers that came down on the picture itself. Android tells the picture about all fingers on the phone once one
 * of them is on it, also about one that rests on a button. Neither class here knows anything of Android.
 */
class Landed {
    private val here = mutableSetOf<Int>()
    val none get() = here.isEmpty()

    fun down(id: Int, onPicture: Boolean) {
        if (onPicture) here += id else here -= id
    }

    fun up(id: Int) {
        here -= id
    }

    fun clear() = here.clear()

    operator fun contains(id: Int) = id in here
}

/** The buttons of a real mouse, one bit for each. Beside the picture nothing may be clicked by accident. */
class MouseButtons {
    /** The PC holds these. */
    var held = 0
        private set

    /** These went down beside the picture. Until they come up they mean nothing, wherever the mouse goes. */
    private var beside = 0

    /** Returns the ones that change on the PC, and whether they go down. */
    fun change(down: Int, inside: Boolean, bits: Iterable<Int>): List<Pair<Int, Boolean>> {
        beside = beside and down
        if (!inside) beside = beside or (down and held.inv())
        val wanted = down and beside.inv()
        val changes = bits.filter { (wanted xor held) and it != 0 }.map { it to (wanted and it != 0) }
        held = wanted
        return changes
    }

    fun clear() {
        held = 0
        beside = 0
    }
}
