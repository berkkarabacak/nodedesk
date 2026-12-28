package dev.nodedesk.app

import android.view.KeyCharacterMap
import android.view.KeyEvent
import androidx.compose.runtime.mutableStateListOf

/** Virtual-key codes of Windows. */
object Vk {
    const val BACKSPACE = 0x08
    const val TAB = 0x09
    const val ENTER = 0x0D
    const val SHIFT = 0x10
    const val CTRL = 0x11
    const val ALT = 0x12
    const val ESC = 0x1B
    const val SPACE = 0x20
    const val PAGE_UP = 0x21
    const val PAGE_DOWN = 0x22
    const val END = 0x23
    const val HOME = 0x24
    const val LEFT = 0x25
    const val UP = 0x26
    const val RIGHT = 0x27
    const val DOWN = 0x28
    const val PRINT = 0x2C
    const val INSERT = 0x2D
    const val DELETE = 0x2E
    const val WIN = 0x5B

    /** The key that opens the menu of what is marked. */
    const val MENU = 0x5D
    const val F1 = 0x70
    const val BROWSER_BACK = 0xA6
}

/** The key that a character has in a shortcut such as Ctrl+C. */
fun vkOf(character: Char): Int? = when (val c = character.uppercaseChar()) {
    in 'A'..'Z', in '0'..'9' -> c.code
    ' ' -> Vk.SPACE
    ';' -> 0xBA
    '+', '=' -> 0xBB
    ',' -> 0xBC
    '-' -> 0xBD
    '.' -> 0xBE
    '/' -> 0xBF
    '`' -> 0xC0
    '[' -> 0xDB
    '\\' -> 0xDC
    ']' -> 0xDD
    '\'' -> 0xDE
    else -> null
}

/** Letters of Cyrillic and Greek keyboards, and the key that each has on most of them. */
private const val OTHER_LETTERS = "йцукенгшщзфывапролдячсмитьіςερτυθιοπασδφγηξκλζχψωβνμ"
private const val THEIR_KEYS = "QWERTYUIOPASDFGHJKLZXCVBNMSWERTYUIOPASDFGHJKLZXCVBNM"

/** The key for a shortcut with such a letter. So Ctrl also copies with the letter that is on the key C there. */
fun placeOf(character: Char): Int? = THEIR_KEYS.getOrNull(OTHER_LETTERS.indexOf(character.lowercaseChar()))?.code

/** The same key on a PC for a key of a keyboard that is connected to the phone. */
fun vkOf(keyCode: Int): Int? = when (keyCode) {
    in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z -> 'A'.code + keyCode - KeyEvent.KEYCODE_A
    in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> '0'.code + keyCode - KeyEvent.KEYCODE_0
    in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12 -> Vk.F1 + keyCode - KeyEvent.KEYCODE_F1
    KeyEvent.KEYCODE_DEL -> Vk.BACKSPACE
    KeyEvent.KEYCODE_TAB -> Vk.TAB
    KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER, KeyEvent.KEYCODE_DPAD_CENTER -> Vk.ENTER
    KeyEvent.KEYCODE_ESCAPE -> Vk.ESC
    KeyEvent.KEYCODE_SPACE -> Vk.SPACE
    KeyEvent.KEYCODE_PAGE_UP -> Vk.PAGE_UP
    KeyEvent.KEYCODE_PAGE_DOWN -> Vk.PAGE_DOWN
    KeyEvent.KEYCODE_MOVE_END -> Vk.END
    KeyEvent.KEYCODE_MOVE_HOME -> Vk.HOME
    KeyEvent.KEYCODE_DPAD_LEFT -> Vk.LEFT
    KeyEvent.KEYCODE_DPAD_UP -> Vk.UP
    KeyEvent.KEYCODE_DPAD_RIGHT -> Vk.RIGHT
    KeyEvent.KEYCODE_DPAD_DOWN -> Vk.DOWN
    KeyEvent.KEYCODE_FORWARD_DEL -> Vk.DELETE
    KeyEvent.KEYCODE_INSERT -> Vk.INSERT
    KeyEvent.KEYCODE_BREAK -> 0x13
    KeyEvent.KEYCODE_MENU -> Vk.MENU
    KeyEvent.KEYCODE_FORWARD -> 0xA7
    KeyEvent.KEYCODE_META_LEFT -> Vk.WIN
    KeyEvent.KEYCODE_META_RIGHT -> 0x5C
    KeyEvent.KEYCODE_SHIFT_LEFT -> 0xA0
    KeyEvent.KEYCODE_SHIFT_RIGHT -> 0xA1
    KeyEvent.KEYCODE_CTRL_LEFT -> 0xA2
    KeyEvent.KEYCODE_CTRL_RIGHT -> 0xA3
    KeyEvent.KEYCODE_ALT_LEFT -> 0xA4
    KeyEvent.KEYCODE_NUMPAD_MULTIPLY -> 0x6A
    KeyEvent.KEYCODE_NUMPAD_ADD -> 0x6B
    KeyEvent.KEYCODE_NUMPAD_SUBTRACT -> 0x6D
    KeyEvent.KEYCODE_NUMPAD_DIVIDE -> 0x6F
    KeyEvent.KEYCODE_SEMICOLON -> 0xBA
    KeyEvent.KEYCODE_EQUALS -> 0xBB
    KeyEvent.KEYCODE_COMMA -> 0xBC
    KeyEvent.KEYCODE_MINUS -> 0xBD
    KeyEvent.KEYCODE_PERIOD -> 0xBE
    KeyEvent.KEYCODE_SLASH -> 0xBF
    KeyEvent.KEYCODE_GRAVE -> 0xC0
    KeyEvent.KEYCODE_LEFT_BRACKET -> 0xDB
    KeyEvent.KEYCODE_BACKSLASH -> 0xDC
    KeyEvent.KEYCODE_RIGHT_BRACKET -> 0xDD
    KeyEvent.KEYCODE_APOSTROPHE -> 0xDE
    else -> null
}

/** Pressed and let go alone, these open a menu on the PC. If the PC lets everything go itself, they do not. */
private val OPENS_A_MENU = setOf(Vk.ALT, Vk.WIN, 0x5C, 0xA4)

/** Shift, Ctrl, Alt and Win, as [vkOf] names them. */
private val CHANGES_OTHERS = setOf(Vk.WIN, 0x5C) + (0xA0..0xA4)

/** What an accent writes that stands alone. Android has signs of its own for three of them. */
private fun alone(accent: Int) = when (accent) {
    0x2C6 -> "^"
    0x2CB -> "`"
    0x2DC -> "~"
    else -> String(Character.toChars(accent))
}

/** A keyboard that is connected to the phone. */
class RealKeys {
    private val down = mutableSetOf<Int>()

    /** The accent that waits for its letter. */
    private var accent = 0

    /**
     * Shift of the phone's own keyboard is down. That keyboard writes the large letters itself, so the PC hears of its
     * Shift only while another key is down, for example an arrow that marks text. So it never stays down there.
     */
    var shift = false

    /** The key that has brought this Shift to the PC and takes it away again. */
    private var marks = 0

    /** A key is down that may count for the next one too. */
    val busy get() = shift || down.isNotEmpty()

    /**
     * `character` is what the key writes, 0 for keys such as arrows. Text goes to the PC
     * as text, because the keyboard there may have another language. Returns `null` for
     * keys that belong to the phone.
     */
    fun press(keyCode: Int, character: Int, shortcut: Boolean): List<Input>? {
        // It only chooses the third character of a key.
        if (keyCode == KeyEvent.KEYCODE_ALT_RIGHT) return emptyList()
        val before = accent
        if (character and KeyCharacterMap.COMBINING_ACCENT != 0 && !shortcut) {
            val new = character and KeyCharacterMap.COMBINING_ACCENT_MASK
            // As on a PC: the second one shows that no letter comes, and both are written.
            accent = if (before == 0) new else 0
            return if (before == 0) emptyList() else listOf(Input.Text(alone(before) + alone(new)))
        }
        if ((character > ' '.code || character == ' '.code && before != 0) && !shortcut) {
            accent = 0
            val letter = String(Character.toChars(character))
            if (before == 0) return listOf(Input.Text(letter))
            if (character == ' '.code) return listOf(Input.Text(alone(before)))
            val whole = KeyCharacterMap.getDeadChar(before, character)
            return listOf(Input.Text(if (whole == 0) alone(before) + letter else String(Character.toChars(whole))))
        }
        val vk = vkOf(keyCode) ?: return null
        // A large letter can have an accent too.
        if (keyCode != KeyEvent.KEYCODE_SHIFT_LEFT && keyCode != KeyEvent.KEYCODE_SHIFT_RIGHT) accent = 0
        val brings = shift && vk !in CHANGES_OTHERS && down.none { it == 0xA0 || it == 0xA1 }
        if (brings) {
            marks = vk
            down += 0xA0
        }
        down += vk
        return listOfNotNull(Input.Key(0xA0, true).takeIf { brings }, Input.Key(vk, true))
    }

    fun lift(keyCode: Int): List<Input>? {
        if (keyCode == KeyEvent.KEYCODE_ALT_RIGHT) return emptyList()
        val vk = vkOf(keyCode) ?: return null
        if (!down.remove(vk)) return emptyList()
        val up = Input.Key(vk, false)
        if (vk != marks) return listOf(up)
        marks = 0
        down -= 0xA0
        return listOf(up, Input.Key(0xA0, false))
    }

    /** From now on something else hears the keyboard. The PC would never learn that these keys came up. */
    fun leave(): List<Input> {
        val up = if (down.any { it in OPENS_A_MENU }) listOf(Input.Release) else down.reversed().map { Input.Key(it, false) }
        accent = 0
        shift = false
        marks = 0
        down.clear()
        return up
    }
}

/** The keys that a phone's keyboard lacks. */
class ExtraKeys(private val out: Outbox) {
    /** Ctrl, Alt, Shift and Win are held down on the PC until the next key or click. */
    val held = mutableStateListOf<Int>()

    /** With Shift alone the keyboard still writes. */
    val shortcut get() = held.any { it != Vk.SHIFT }

    fun hold(vk: Int) {
        val down = held.remove(vk).not()
        if (down) held.add(vk)
        out.key(vk, down)
    }

    fun press(vk: Int) {
        step(vk)
        free()
    }

    /** One of many steps of the same key. The held keys count for all of them. */
    fun step(vk: Int) {
        out.key(vk, true)
        out.key(vk, false)
    }

    /** For example Ctrl and C. */
    fun together(vararg vks: Int) {
        drop()
        vks.forEach { out.key(it, true) }
        vks.reversed().forEach { out.key(it, false) }
    }

    /** Presses the keys for this. Returns false if it is nothing that keys can do. */
    fun act(deed: Deed): Boolean {
        when (deed) {
            is Mine -> together(*deed.vks.toIntArray())
            Action.LastWindow -> together(Vk.ALT, Vk.TAB)
            Action.AllWindows -> together(Vk.WIN, Vk.TAB)
            Action.NextDesktop -> together(Vk.CTRL, Vk.WIN, Vk.RIGHT)
            Action.PreviousDesktop -> together(Vk.CTRL, Vk.WIN, Vk.LEFT)
            Action.TaskManager -> together(Vk.CTRL, Vk.SHIFT, Vk.ESC)
            Action.Desktop -> together(Vk.WIN, 'D'.code)
            Action.Start -> together(Vk.WIN)
            Action.Copy -> together(Vk.CTRL, 'C'.code)
            Action.Paste -> together(Vk.CTRL, 'V'.code)
            Action.Undo -> together(Vk.CTRL, 'Z'.code)
            Action.Esc -> press(Vk.ESC)
            Action.Enter -> press(Vk.ENTER)
            Action.Back -> together(Vk.BROWSER_BACK)
            else -> return false
        }
        return true
    }

    /** What a keyboard wrote. With a held key it is a shortcut and not text. */
    fun write(steps: List<Input>) {
        for (step in steps) {
            when (step) {
                is Input.Key -> {
                    out.key(step.vk, step.down)
                    if (!step.down) free()
                }
                is Input.Text -> {
                    val writes = !shortcut
                    val letter = step.text.first()
                    val vk = if (held.isEmpty()) null else vkOf(letter) ?: placeOf(letter).takeIf { shortcut }
                    if (vk != null) press(vk) else free()
                    val rest = if (vk != null) step.text.drop(1) else step.text
                    // Whoever wants a shortcut does not want text in place of what is marked.
                    if (writes && rest.isNotEmpty()) out.text(rest)
                }
                Input.Release -> {
                    out.release()
                    again()
                }
                else -> {}
            }
        }
    }

    /** The PC has let go of everything, but the person still holds these. */
    fun again() = held.forEach { out.key(it, true) }

    fun free() {
        held.asReversed().forEach { out.key(it, false) }
        held.clear()
    }

    /** The person wants something else than a key with these. Alone, Alt and Win would open a menu. */
    fun drop() {
        if (held.none { it in OPENS_A_MENU }) return free()
        held.clear()
        out.release()
    }
}
