package dev.nodedesk.app

import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// The see-through keyboard without its look: which keys it has, where they are, and what fingers on them mean. It knows
// nothing of Android, whoever asks brings the time, and nothing that is written stays here.

/** The keyboard that opens for a field for text. */
enum class KeyboardKind { Phone, SeeThrough }

/**
 * Which letters stand where, in three rows. A new one is one more line here. Accents that people [often] need there come
 * before the others of their letter.
 */
enum class Alphabet(@param:StringRes val title: Int, val often: String, vararg val rows: String) {
    Qwerty(R.string.alphabet_qwerty, "", "qwertyuiop", "asdfghjkl", "zxcvbnm"),
    Qwertz(R.string.alphabet_qwertz, "ß", "qwertzuiopü", "asdfghjklöä", "yxcvbnm"),
    Azerty(R.string.alphabet_azerty, "àçù", "azertyuiop", "qsdfghjklm", "wxcvbn'"),
    Turkish(R.string.alphabet_turkish, "", "qwertyuıopğü", "asdfghjklşi", "zxcvbnmöç"),
    ;

    fun large(letter: String) = when {
        letter == "i" && this == Turkish -> "İ"
        letter == "ß" -> "ẞ" // Otherwise it would become SS.
        else -> letter.uppercase(Locale.ROOT)
    }

    /** What holding a key offers. What has a key of its own is not there again. */
    fun more(sign: String, large: Boolean): List<String> = MORE[sign].orEmpty().map { "$it" }
        .filter { one -> rows.none { one in it } }.sortedBy { it !in often }
        // The large one without a dot is the usual I.
        .map { if (!large) it else if (it == "ı") "İ" else large(it) }
}

/** The first one stands above the finger, so holding and lifting writes it. */
private val MORE = mapOf(
    "a" to "äâàáåãæăąā", "c" to "çćč", "d" to "ďđð", "e" to "éèêëęěē", "g" to "ğ", "i" to "ıîïíìī", "l" to "łľ", "n" to "ñńň",
    "o" to "öóòôøõœő", "r" to "řŕ", "s" to "şßśšș", "t" to "ťțþ", "u" to "üúùûůűū", "y" to "ýÿ", "z" to "žźż",
    "." to "?!:@/-_…", "," to ";'\"", "?" to "¿", "!" to "¡", "-" to "–—", "'" to "’‘", "\"" to "“”„", "€" to "$£¥₺", "0" to "°",
)

private val SIGNS = listOf("1234567890", "@#€_&-+()/", "*\"':;!?")
private val MORE_SIGNS = listOf("[]{}<>^~`|", "\\=%$£¥₺°§•", "„“”«»×÷")

/** How a screen reader calls a sign. Letters and digits are said as they are. */
val SIGN_NAMES = mapOf(
    "." to R.string.key_point, "," to R.string.key_comma, "+" to R.string.key_plus, "-" to R.string.key_minus,
    "@" to R.string.mark_at, "#" to R.string.mark_hash, "€" to R.string.mark_euro, "_" to R.string.mark_underscore, "&" to R.string.mark_and,
    "(" to R.string.mark_round_open, ")" to R.string.mark_round_close, "/" to R.string.mark_slash, "*" to R.string.mark_star,
    "\"" to R.string.mark_quote, "'" to R.string.mark_apostrophe, ":" to R.string.mark_colon, ";" to R.string.mark_semicolon,
    "!" to R.string.mark_exclamation, "?" to R.string.mark_question, "[" to R.string.mark_square_open, "]" to R.string.mark_square_close,
    "{" to R.string.mark_curly_open, "}" to R.string.mark_curly_close, "<" to R.string.mark_less, ">" to R.string.mark_greater,
    "^" to R.string.mark_caret, "~" to R.string.mark_tilde, "`" to R.string.mark_backtick, "|" to R.string.mark_bar,
    "\\" to R.string.mark_backslash, "=" to R.string.mark_equals, "%" to R.string.mark_percent, "$" to R.string.mark_dollar,
    "£" to R.string.mark_pound, "¥" to R.string.mark_yen, "₺" to R.string.mark_lira, "°" to R.string.mark_degree, "§" to R.string.mark_section,
    "•" to R.string.mark_bullet, "„" to R.string.mark_quote_low, "“" to R.string.mark_quote_open, "”" to R.string.mark_quote_close,
    "«" to R.string.mark_arrows_left, "»" to R.string.mark_arrows_right, "×" to R.string.mark_times, "÷" to R.string.mark_divided,
    "¿" to R.string.mark_question_down, "¡" to R.string.mark_exclamation_down, "–" to R.string.mark_dash, "—" to R.string.mark_dash_long,
    "‘" to R.string.mark_single_open, "’" to R.string.mark_single_close, "…" to R.string.mark_dots,
)

/** The keyboard has three sides, and shows one of them. */
enum class Side { Letters, Signs, MoreSigns }

/** What a key is for. */
sealed interface Use {
    data class Write(val sign: String) : Use
    data class Turn(val to: Side) : Use
    data object Shift : Use
    data object Delete : Use
    data object Space : Use
    data object Enter : Use
}

/** One key: its [row] from 0, and where it begins and ends, from 0 at the left edge of the keyboard to 1 at the right one. */
data class Cap(val use: Use, val row: Int, val left: Float, val right: Float)

/** The rows with letters. Above them is one more with the extra keys. */
const val LETTER_ROWS = 4

/** What is free below the last row, in dp. */
const val UNDER = 4f

/**
 * How high every row is in a window of this [height], in dp. A phone that lies keeps half of the picture free. An upright
 * one often has room for the bar between the picture and the keyboard, so the keys are not as high as they could be.
 */
fun rowHeight(height: Float): Float {
    val rows = LETTER_ROWS + 1
    return (height / 2 / rows).coerceIn(28f, 46f).coerceAtMost((height - UNDER) / rows)
}

/** The keys of one side. Keys next to each other touch: whoever draws them leaves the gaps. */
fun caps(alphabet: Alphabet, side: Side): List<Cap> {
    val rows = when (side) {
        Side.Letters -> alphabet.rows.asList()
        Side.Signs -> SIGNS
        Side.MoreSigns -> MORE_SIGNS
    }
    val columns = rows.maxOf { it.length }.toFloat()
    fun signs(row: Int) = rows[row].map { Use.Write("$it") to 1f }

    /** Each key with its width in columns. A short row stands in the middle. */
    fun row(row: Int, keys: List<Pair<Use, Float>>): List<Cap> {
        var at = (columns - keys.map { it.second }.sum()) / 2
        return keys.map { (use, width) -> Cap(use, row, at / columns, (at + width) / columns).also { at += width } }
    }
    val aside = (columns - rows[2].length) / 2
    val first = when (side) {
        Side.Letters -> Use.Shift
        Side.Signs -> Use.Turn(Side.MoreSigns)
        Side.MoreSigns -> Use.Turn(Side.Signs)
    }
    val turn = Use.Turn(if (side == Side.Letters) Side.Signs else Side.Letters)
    val tenth = columns / 10
    return row(0, signs(0)) + row(1, signs(1)) + row(2, listOf(first to aside) + signs(2) + (Use.Delete to aside)) + row(
        3, listOf(turn to 1.5f * tenth, Use.Write(",") to tenth, Use.Space to 5 * tenth, Use.Write(".") to tenth, Use.Enter to 1.5f * tenth),
    )
}

/** The key at this place, or the next one in the same row. [y] counts in rows. `null` if the finger has left the keyboard. */
fun List<Cap>.at(x: Float, y: Float): Cap? {
    if (y < -1 || y > LETTER_ROWS + 1) return null
    val row = floor(y).toInt().coerceIn(0, LETTER_ROWS - 1)
    return filter { it.row == row }.minByOrNull { max(it.left - x, x - it.right) }
}

/** What a held key offers: the first one is right above the key, and the others go on to the side with more room. */
class Fan(val all: List<String>, private val first: Float, private val step: Float) {
    val width get() = abs(step)
    fun left(n: Int) = first + n * step - width / 2
    fun at(x: Float) = ((x - first) / step).roundToInt().coerceIn(all.indices)
}

/** Every cell is as wide as its key, or as a finger needs it ([least]), or as the room allows. */
fun fan(cap: Cap, all: List<String>, least: Float): Fan {
    val middle = (cap.left + cap.right) / 2
    val right = middle <= 0.5f
    val width = min(max(cap.right - cap.left, least), (if (right) 1 - middle else middle) / (all.size - 0.5f))
    return Fan(all, middle.coerceIn(width / 2, 1 - width / 2), if (right) width else -width)
}

/** Which letters are large: none, only the next one, or all of them until Shift is pressed again. */
enum class Shift { Off, Once, Locked }

/** Two taps on Shift within so many milliseconds lock it. */
private const val TWICE = 400L

/** A held Delete repeats after so many milliseconds. */
private const val REPEATS = 50L

/** So far a finger may slip off its key before it means the next one, as part of that key. */
private const val SLIPS_OFF = 0.3f

/** A finger on a key. [next]: when holding it does something. [done]: it has done what it came for and only rests there. */
data class Finger(val cap: Cap, val next: Long, val done: Boolean = false, val fan: Fan? = null, val chosen: Int = 0)

/**
 * Turns fingers on the see-through keyboard into text and keys for the PC. A key counts when its finger is lifted, or when
 * the next finger comes down, because people who write fast lift the first one later. Letters go to the PC as text like
 * those of the phone's keyboard, and [keys] makes shortcuts of them while Ctrl, Alt or Win is held. Places are given as in
 * [Cap] and [at]. [hold]: so long a finger rests on a key until it is held, in milliseconds.
 */
class Typist(private val alphabet: Alphabet, private val hold: Long, private val keys: ExtraKeys, private val feel: (Buzz) -> Unit = {}) {
    var side by mutableStateOf(Side.Letters)
        private set
    var shift by mutableStateOf(Shift.Off)
        private set
    private val sides = Side.entries.associateWith { caps(alphabet, it) }
    val caps: List<Cap> get() = sides.getValue(side)
    val fingers = mutableStateMapOf<Long, Finger>()

    /** What a finger needs to choose one of several accents, as part of the width of the keyboard. */
    var least = 0.1f

    val large get() = side == Side.Letters && shift != Shift.Off
    private var shiftedAt = 0L

    /** Something was written while a finger stayed on Shift, so lifting that ends the large letters. */
    private var together = false

    /** What the key writes now. */
    fun writes(sign: String) = if (large) alphabet.large(sign) else sign
    fun more(use: Use) = if (use is Use.Write) alphabet.more(use.sign, large) else emptyList()

    fun down(id: Long, x: Float, y: Float, now: Long) {
        pass(now)
        for (other in fingers.keys.toList()) finish(other, now)
        val cap = caps.at(x, y) ?: return
        feel(Buzz.Key)
        // These two act at once. The others wait, because the finger may still slide to another key.
        if (cap.use == Use.Delete) keys.step(Vk.BACKSPACE)
        if (cap.use == Use.Shift) shift(now)
        fingers[id] = Finger(cap, now + hold, done = cap.use == Use.Shift)
    }

    fun move(id: Long, x: Float, y: Float, now: Long) {
        pass(now)
        val finger = fingers[id]?.takeIf { !it.done } ?: return
        val cap = finger.cap
        if (finger.fan != null) {
            val chosen = finger.fan.at(x)
            if (chosen == finger.chosen) return
            feel(Buzz.Tick)
            fingers[id] = finger.copy(chosen = chosen)
            return
        }
        val aside = max(cap.left - x, x - cap.right) / (cap.right - cap.left)
        val over = max(cap.row - y, y - cap.row - 1)
        if (cap.use == Use.Delete || max(aside, over) <= SLIPS_OFF) return
        val to = caps.at(x, y)
        // Whoever slides off the keyboard, or to a key that acts at once, wants nothing.
        fingers[id] = if (to == null || to.use == Use.Delete || to.use == Use.Shift) finger.copy(done = true) else if (to == cap) return else Finger(to, now + hold)
    }

    fun up(id: Long, now: Long) {
        pass(now)
        finish(id, now)
        val finger = fingers.remove(id) ?: return
        if (finger.cap.use != Use.Shift || !together) return
        together = false
        shift = Shift.Off
    }

    /** The system has taken the fingers away. Nothing more is written. */
    fun cancel() {
        if (fingers.values.any { it.cap.use == Use.Delete && !it.done }) keys.free()
        if (together) shift = Shift.Off
        together = false
        fingers.clear()
    }

    /** What only time decides. It is asked for every picture and before every touch, because a busy phone draws too late. */
    fun pass(now: Long) {
        for ((id, finger) in fingers.toList()) {
            if (finger.done || finger.fan != null || now < finger.next) continue
            if (finger.cap.use == Use.Delete) {
                keys.step(Vk.BACKSPACE)
                fingers[id] = finger.copy(next = now + REPEATS)
                continue
            }
            val more = more(finger.cap.use)
            if (more.isEmpty()) continue
            feel(Buzz.Hold)
            fingers[id] = finger.copy(fan = fan(finger.cap, more, least))
        }
    }

    private fun finish(id: Long, now: Long) {
        val finger = fingers[id]?.takeIf { !it.done } ?: return
        fingers[id] = finger.copy(done = true, fan = null)
        if (finger.cap.use == Use.Delete) keys.free() // It has deleted already, and Ctrl counted for all of it.
        else if (finger.fan != null) write(finger.fan.all[finger.chosen])
        else tap(finger.cap.use, now)
    }

    /** A whole tap, also that of a screen reader. */
    fun tap(use: Use, now: Long) {
        when (use) {
            is Use.Write -> write(writes(use.sign))
            is Use.Turn -> side = use.to
            Use.Shift -> shift(now)
            Use.Delete -> keys.press(Vk.BACKSPACE)
            // As on a real keyboard these two also press buttons on the PC.
            Use.Space -> keys.press(Vk.SPACE)
            Use.Enter -> keys.press(Vk.ENTER)
        }
    }

    fun write(text: String) {
        // The person sees that Shift is on, so Ctrl + Shift + Z must not become Ctrl + Z.
        if (large && keys.shortcut && Vk.SHIFT !in keys.held) keys.hold(Vk.SHIFT)
        keys.write(listOf(Input.Text(text)))
        if (shift != Shift.Once) return
        if (fingers.values.any { it.cap.use == Use.Shift }) together = true else shift = Shift.Off
    }

    /** Two quick taps are too quick for a screen reader. */
    fun lock() {
        shift = Shift.Locked
    }

    private fun shift(now: Long) {
        shift = when {
            shift == Shift.Off -> Shift.Once
            shift == Shift.Once && now - shiftedAt <= TWICE -> Shift.Locked
            else -> Shift.Off
        }
        shiftedAt = now
    }
}
