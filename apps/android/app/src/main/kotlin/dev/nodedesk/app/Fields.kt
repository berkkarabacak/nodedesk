package dev.nodedesk.app

// Times in milliseconds.

/** A finger may come back for a second tap, so the keyboard does not open sooner after the first one. */
const val SOONEST = 300L

/** A keyboard that opens later than this would surprise people who do something else already. */
const val LATEST = 2_500L

/** Whoever closes the keyboard is done with typing. Changing to another one closes it only for a moment. */
const val CLOSED = 300L

/** Some keyboards need longer than this to start. Then Android is asked once more. */
const val ASK_AGAIN = 1_500L

/** A keyboard that is not there by now was refused, and the key row must not stand there alone. */
const val GIVE_UP = 4_500L

/** Waits for a keyboard that opens by itself. Nobody else would ask for it a second time. Returns whether it is there. */
suspend fun comes(there: () -> Boolean, again: () -> Unit, wait: suspend (Long) -> Unit): Boolean {
    wait(ASK_AGAIN)
    if (there()) return true
    again()
    wait(GIVE_UP - ASK_AGAIN)
    return there()
}

/**
 * Decides when a tap opens the keyboard: the PC has said that it went into a field for text, and no other touch has
 * begun since. It knows nothing of Android, and whoever asks brings the time.
 */
class Fields {
    /** When the finger was lifted that may have hit a field. `null` once that is decided. */
    private var tapAt: Long? = null
    private var found = false

    /** Where the field is that the last tap hit, if the PC knows that. */
    var area: Area? = null
        private set

    /** When the keyboard was asked for. `null` once it can be seen. */
    private var askedAt: Long? = null

    /** When it began to close. `null` once that is settled. */
    private var closesAt: Long? = null

    /** Android has closed the keyboard, and whoever asks for it now wants it back. */
    val closing get() = closesAt != null

    /** The picture keeps the place in sight that the person types into, until they move it themselves. */
    var follows = false
        private set

    fun moved() {
        follows = false
    }

    /** The person types into another place now. */
    fun follow() {
        follows = true
    }

    fun asked(now: Long) {
        askedAt = now
        closesAt = null
        follow()
    }

    /** The keyboard can be seen. Returns how many milliseconds it took, if somebody waited for it. */
    fun opened(now: Long): Long? {
        val at = askedAt
        askedAt = null
        closesAt = null
        return at?.let { now - it }
    }

    /** It cannot be seen any more. Returns in how many milliseconds it is certain that the person has closed it. */
    fun closes(now: Long): Long {
        closesAt = now
        // Right after a new wish it is still the earlier one that goes.
        return if (askedAt?.let { now - it < ASK_AGAIN } == true) ASK_AGAIN else CLOSED
    }

    /** It is closed for good, and only the next tap opens it by itself again. That may have come already. */
    fun closed() {
        val at = closesAt
        askedAt = null
        closesAt = null
        if (at == null || (tapAt ?: 0) < at) forget()
    }

    /** Another touch begins. */
    fun touched() {
        tapAt = null
        found = false
    }

    /** A finger has clicked and was lifted now. */
    fun tapped(now: Long) {
        tapAt = now
        found = false
        area = null
    }

    /** The PC says that the click went into a field. Returns in how many milliseconds to ask [due], or `null` if never. */
    fun answer(now: Long, area: Area?): Long? {
        val at = tapAt ?: return null
        if (now - at > LATEST) return null
        found = true
        this.area = area
        return (at + SOONEST - now).coerceAtLeast(0)
    }

    /** True only once for a tap: now is the time for the keyboard. */
    fun due(now: Long): Boolean {
        val at = tapAt ?: return false
        if (!found || now - at < SOONEST) return false
        touched()
        return now - at <= LATEST
    }

    /** The field is not there any more. Only the next tap counts again. */
    fun forget() {
        touched()
        area = null
    }
}
