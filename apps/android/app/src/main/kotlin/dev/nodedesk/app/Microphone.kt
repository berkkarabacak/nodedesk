package dev.nodedesk.app

/** Whether the PC hears the microphone of this phone. */
enum class Mic { Off, Starting, On }

/** When the PC hears this phone: by itself, only after the person has turned it on, or while a finger holds the button. */
enum class Hears { ByItself, Switched, Held }

/** What Android lets NodeDesk do with the microphone. [Open]: nobody has said no. [No]: only the button asks again. */
enum class Allowed { Yes, Open, No }

/** What happens with the microphone now. [Ask]: first a sentence that says what it is for, then Android's question. */
enum class Next { Off, On, Ask }

/** So often it may fail in a row. After that it waits for the person, or for a new link to the PC. */
const val TRIES = 2

/** Everything that decides about the microphone. */
data class Ear(
    val hears: Hears,
    /** The person's last word about it. It does not matter while a finger decides. */
    val wanted: Boolean,
    /** A finger is on its button. */
    val held: Boolean,
    val allowed: Allowed,
    /** The PC has said that it can hear a phone. Until it says so again, a new link knows nothing about that. */
    val can: Boolean,
    val linked: Boolean,
    val usable: Boolean,
    /** Somebody sees the page of the PC, and so the sign of the microphone. */
    val seen: Boolean,
    /** The page has nothing left to explain. Two things at once would be too much. */
    val ready: Boolean,
    /** The person speaks to the phone itself at the moment. */
    val dictation: Boolean,
    /** It is on already. */
    val on: Boolean,
    val failures: Int,
    /** It has just failed. To try it again at once would not help. */
    val rests: Boolean,
)

/** The only place that decides about the microphone. Nobody is heard without wanting it and without being able to see it. */
fun next(ear: Ear): Next = with(ear) {
    when {
        !can || !linked || !seen || dictation -> Next.Off
        if (hears == Hears.Held) !held else !wanted -> Next.Off
        failures >= TRIES || rests -> Next.Off
        // Like the microphone of a laptop it stays on while the PC is locked. But it only begins on a page that can be used.
        !on && !(usable && ready) -> Next.Off
        allowed == Allowed.Yes -> Next.On
        // Whoever turns it on is asked by Android at once, and knows why.
        allowed == Allowed.Open && hears == Hears.ByItself -> Next.Ask
        else -> Next.Off
    }
}
