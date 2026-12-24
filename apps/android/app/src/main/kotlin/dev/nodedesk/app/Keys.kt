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
    const val DELETE = 0x2E
    const val WIN = 0x5B
    const val F1 = 0x70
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
    KeyEvent.KEYCODE_INSERT -> 0x2D
    KeyEvent.KEYCODE_BREAK -> 0x13
    KeyEvent.KEYCODE_MENU -> 0x5D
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

/** A keyboard that is connected to the phone. */
class RealKeys {
    private val down = mutableSetOf<Int>()

    /** The accent that waits for its letter. */
    private var accent = 0

    /**
     * `character` is what the key writes, 0 for keys such as arrows. Text goes to the PC
     * as text, because the keyboard there may have another language. Returns `null` for
     * keys that belong to the phone.
     */
    fun press(keyCode: Int, character: Int, shortcut: Boolean): List<Input>? {
        // It only chooses the third character of a key.
        if (keyCode == KeyEvent.KEYCODE_ALT_RIGHT) return emptyList()
        if (character and KeyCharacterMap.COMBINING_ACCENT != 0) {
            accent = character and KeyCharacterMap.COMBINING_ACCENT_MASK
            return emptyList()
        }
        if (character > ' '.code && !shortcut) {
            val whole = if (accent == 0) character else KeyCharacterMap.getDeadChar(accent, character)
            accent = 0
            return listOf(Input.Text(String(Character.toChars(if (whole == 0) character else whole))))
        }
        val vk = vkOf(keyCode) ?: return null
        down += vk
        return listOf(Input.Key(vk, true))
    }

    fun lift(keyCode: Int): List<Input>? {
        if (keyCode == KeyEvent.KEYCODE_ALT_RIGHT) return emptyList()
        val vk = vkOf(keyCode) ?: return null
        return if (down.remove(vk)) listOf(Input.Key(vk, false)) else emptyList()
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
        free()
        vks.forEach { out.key(it, true) }
        vks.reversed().forEach { out.key(it, false) }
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
                    val vk = if (held.isEmpty()) null else vkOf(step.text.first())
                    if (vk != null) press(vk) else free()
                    val rest = if (vk != null) step.text.drop(1) else step.text
                    // Whoever wants a shortcut does not want text in place of what is marked.
                    if (writes && rest.isNotEmpty()) out.text(rest)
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
}
