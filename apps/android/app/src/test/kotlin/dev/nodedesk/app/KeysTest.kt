package dev.nodedesk.app

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KeysTest {
    private val sent = mutableListOf<String>()
    private val out = Outbox {
        sent += when (it) {
            is Input.Key -> (if (it.down) "+" else "-") + it.vk.toString(16)
            is Input.Text -> it.text
            is Input.Press -> "${it.button} ${it.down}"
            else -> "$it"
        }
    }
    private val keys = ExtraKeys(out)
    private fun took() = sent.joinToString(" ").also { sent.clear() }

    @Test
    fun keysOfARealKeyboardAreTheSameOnThePc() {
        val same = mapOf(
            KeyEvent.KEYCODE_A to 0x41, KeyEvent.KEYCODE_Z to 0x5A, KeyEvent.KEYCODE_9 to 0x39,
            KeyEvent.KEYCODE_F12 to 0x7B, KeyEvent.KEYCODE_DEL to 0x08, KeyEvent.KEYCODE_FORWARD_DEL to 0x2E,
            KeyEvent.KEYCODE_DPAD_LEFT to 0x25, KeyEvent.KEYCODE_ALT_LEFT to 0xA4, KeyEvent.KEYCODE_NUMPAD_ADD to 0x6B,
        )
        for ((code, vk) in same) assertEquals(vk, vkOf(code))
        for (code in listOf(KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_HOME)) assertNull(vkOf(code))
    }

    @Test
    fun aRealKeyboardWritesTextAndPressesTheRest() {
        val real = RealKeys()
        val down = { code: Int, character: Char, shortcut: Boolean -> keys.write(real.press(code, character.code, shortcut)!!) }
        val up = { code: Int -> keys.write(real.lift(code)!!) }
        down(KeyEvent.KEYCODE_SHIFT_LEFT, Char(0), false)
        down(KeyEvent.KEYCODE_S, 'Ş', false)
        up(KeyEvent.KEYCODE_S)
        up(KeyEvent.KEYCODE_SHIFT_LEFT)
        assertEquals("+a0 Ş -a0", took())
        down(KeyEvent.KEYCODE_CTRL_LEFT, Char(0), false)
        down(KeyEvent.KEYCODE_C, 'c', true)
        up(KeyEvent.KEYCODE_C)
        up(KeyEvent.KEYCODE_CTRL_LEFT)
        assertEquals("+a2 +43 -43 -a2", took())
        down(KeyEvent.KEYCODE_SPACE, ' ', false)
        down(KeyEvent.KEYCODE_SPACE, ' ', false)
        up(KeyEvent.KEYCODE_SPACE)
        down(KeyEvent.KEYCODE_ENTER, '\n', false)
        assertEquals("space and Enter also press buttons", "+20 +20 -20 +d", took())
        down(KeyEvent.KEYCODE_ALT_RIGHT, Char(0), false)
        down(KeyEvent.KEYCODE_Q, '@', false)
        assertEquals("@", took())
        assertNull(real.press(KeyEvent.KEYCODE_VOLUME_UP, 0, false))
    }

    @Test
    fun aHeldKeyCountsForOneKey() {
        keys.hold(Vk.CTRL)
        keys.write(listOf(Input.Text("c")))
        keys.write(listOf(Input.Text("c")))
        assertEquals("+11 +43 -43 -11 c", took())
        keys.hold(Vk.CTRL)
        keys.hold(Vk.SHIFT)
        keys.press(Vk.ESC)
        assertEquals("+11 +10 +1b -1b -10 -11", took())
        assertEquals(0, keys.held.size)
    }

    @Test
    fun aHeldKeyCanBeLetGoAgain() {
        keys.hold(Vk.WIN)
        keys.hold(Vk.WIN)
        assertEquals("the start menu opens", "+5b -5b", took())
    }

    @Test
    fun aHeldKeyCountsForAClick() {
        out.clicked = keys::free
        keys.hold(Vk.CTRL)
        out.click(Button.Left)
        assertEquals("+11 Left true Left false -11", took())
    }

    @Test
    fun aHeldKeyStaysDownWhenAGestureIsCutOff() {
        out.clicked = keys::free
        keys.hold(Vk.CTRL)
        out.release()
        keys.again()
        out.click(Button.Left)
        assertEquals("+11 Release +11 Left true Left false -11", took())
    }

    @Test
    fun aShortcutNeverWritesOverWhatIsMarked() {
        for ((word, shortcut) in listOf("ş" to "+11 -11", "save" to "+11 +53 -53 -11")) {
            keys.hold(Vk.CTRL)
            keys.write(listOf(Input.Text(word)))
            assertEquals(word, shortcut, took())
        }
        for ((word, text) in listOf("ş" to "+10 -10 ş", "save" to "+10 +53 -53 -10 ave")) {
            keys.hold(Vk.SHIFT)
            keys.write(listOf(Input.Text(word)))
            assertEquals("with Shift it is still text", text, took())
        }
    }

    @Test
    fun aHeldKeyCountsForAllStepsOfAnArrow() {
        keys.hold(Vk.SHIFT)
        repeat(2) { keys.step(Vk.RIGHT) }
        keys.free()
        assertEquals("+10 +27 -27 +27 -27 -10", took())
    }

    @Test
    fun shortcutsAreCompleteAndFreeOfOtherKeys() {
        keys.hold(Vk.SHIFT)
        keys.together(Vk.CTRL, 'C'.code)
        assertEquals("+10 -10 +11 +43 -43 -11", took())
    }
}
