package dev.nodedesk.app

/**
 * Finds out what the engine must hear about the phone's network: `tell` gets true for another one, and false if
 * something about the same one is different. Android itself reports much more, and the same things again and again.
 * `N` is a network, `L` what Android says about it.
 */
class Networks<N, L>(private var network: N?, private val tell: (other: Boolean) -> Unit) {
    private var looks: L? = null

    /** The phone uses this one, perhaps for a long time already. */
    fun use(now: N) {
        if (now == network) return
        network = now
        looks = null
        tell(true)
    }

    fun look(now: L) {
        val before = looks
        looks = now
        if (before != null && before != now) tell(false)
    }

    /** Now there is none. The next one counts as another one, also if it is the same. */
    fun lose() {
        network = null
        looks = null
    }
}
