package dev.nodedesk.app

import android.view.KeyCharacterMap
import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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
            KeyEvent.KEYCODE_FORWARD to 0xA7,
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

    /** What Android says about the keys for accents, and what they write alone. */
    private val accents = mapOf(0x2C6 to "^", 0x2CB to "`", 0x2DC to "~", 0xB4 to "´", 0xA8 to "¨")

    /** Android's own table of letters with accents is not here, so none fits. */
    private fun write(vararg keys: Pair<Int, Int>, shortcut: Boolean = false, real: RealKeys = RealKeys()): String {
        for ((code, character) in keys) real.press(code, character, shortcut)?.let(this.keys::write)
        return took()
    }

    private fun dead(accent: Int) = KeyEvent.KEYCODE_GRAVE to (accent or KeyCharacterMap.COMBINING_ACCENT)
    private val space = KeyEvent.KEYCODE_SPACE to ' '.code
    private val x = KeyEvent.KEYCODE_X to 'x'.code

    @Test
    fun anAccentCanStandAlone() {
        for ((accent, alone) in accents) {
            assertEquals("it waits for its letter", "", write(dead(accent)))
            assertEquals("with a space", alone, write(dead(accent), space))
            assertEquals("twice", alone + alone, write(dead(accent), dead(accent)))
            assertEquals("before a letter that has none", alone + "x", write(dead(accent), x))
            assertEquals("only once", "$alone x", write(dead(accent), space, x))
            assertEquals("$alone$alone x", write(dead(accent), dead(accent), x))
        }
        assertEquals("a space is a key as long as no accent waits", "+20", write(space))
    }

    @Test
    fun anAccentNeverLandsOnALaterLetter() {
        val back = KeyEvent.KEYCODE_DEL to 0
        assertEquals("+8 x", write(dead(0x2C6), back, x))
        assertEquals("+25 x", write(dead(0x2C6), KeyEvent.KEYCODE_DPAD_LEFT to 0, x))
        val real = RealKeys()
        write(dead(0x2C6), real = real)
        assertEquals("+43", write(KeyEvent.KEYCODE_C to 'c'.code, shortcut = true, real = real))
        assertEquals("x", write(x, real = real))
        assertEquals("a large letter can have one", "+a0 ^x", write(dead(0x2C6), KeyEvent.KEYCODE_SHIFT_LEFT to 0, x))
        write(dead(0x2C6), real = real)
        real.leave()
        assertEquals("x", write(x, real = real))
    }

    @Test
    fun whatIsStillDownComesUpWhenSomethingElseHearsTheKeyboard() {
        val real = RealKeys()
        write(KeyEvent.KEYCODE_SHIFT_LEFT to 0, KeyEvent.KEYCODE_DPAD_LEFT to 0, real = real)
        keys.write(real.leave())
        assertEquals("-25 -a0", took())
        assertEquals("only once", emptyList<Input>(), real.leave())
        assertEquals(emptyList<Input>(), real.lift(KeyEvent.KEYCODE_DPAD_LEFT))
        for (code in listOf(KeyEvent.KEYCODE_ALT_LEFT, KeyEvent.KEYCODE_META_LEFT, KeyEvent.KEYCODE_META_RIGHT)) {
            write(code to 0, real = real)
            keys.write(real.leave())
            assertEquals("alone it would open a menu", "Release", took())
        }
    }

    /** Presses a key, or lets it go if there is a minus before it. */
    private fun RealKeys.play(vararg codes: Int): String {
        for (code in codes) keys.write(if (code < 0) lift(-code)!! else press(code, 0, true)!!)
        return took()
    }

    private val left = KeyEvent.KEYCODE_DPAD_LEFT
    private val right = KeyEvent.KEYCODE_DPAD_RIGHT
    private val ctrl = KeyEvent.KEYCODE_CTRL_LEFT
    private val shift = KeyEvent.KEYCODE_SHIFT_LEFT

    @Test
    fun shiftOfThePhonesKeyboardIsOnThePcOnlyAroundOtherKeys() {
        val real = RealKeys()
        real.shift = true
        assertEquals("it marks text", "+a0 +25 -25 -a0 +a0 +27 -27 -a0", real.play(left, -left, right, -right))
        assertEquals("a key that repeats", "+a0 +25 +25 +25 -25 -a0", real.play(left, left, left, -left))
        assertEquals("the first of two keys brings it", "+a0 +25 +27 -25 -a0 -27", real.play(left, right, -left, -right))
        assertEquals("the letter is large already", "Ş", write(KeyEvent.KEYCODE_S to 'Ş'.code, real = real))
        assertEquals("together with Ctrl", "+a2 +a0 +25 -25 -a0 -a2", real.play(ctrl, left, -left, -ctrl))
        real.play(left)
        real.shift = false
        assertEquals("Shift came up before the arrow", "-25 -a0", real.play(-left))
        assertEquals("+25 -25", real.play(left, -left))
    }

    @Test
    fun shiftOfTwoKeyboardsGoesDownOnce() {
        val real = RealKeys()
        real.play(shift)
        real.shift = true
        assertEquals("+25 -25", real.play(left, -left))
        assertEquals("-a0", real.play(-shift))
    }

    @Test
    fun shiftOfThePhonesKeyboardIsGoneWhenSomethingElseHearsTheKeyboard() {
        val real = RealKeys()
        real.shift = true
        real.play(left)
        keys.write(real.leave())
        assertEquals("-25 -a0", took())
        assertFalse(real.busy)
        assertEquals("+25 -25", real.play(left, -left))
    }

    /** As long as this is so, the phone's keyboard may not start again. */
    @Test
    fun aKeyIsBusyUntilEverythingIsUp() {
        val real = RealKeys()
        assertFalse(real.busy)
        write(KeyEvent.KEYCODE_S to 's'.code, real = real)
        assertFalse("text is never down", real.busy)
        for (code in listOf(shift, KeyEvent.KEYCODE_SHIFT_RIGHT, ctrl, KeyEvent.KEYCODE_ALT_LEFT, KeyEvent.KEYCODE_META_LEFT, left)) {
            real.play(code)
            assertTrue("$code", real.busy)
            real.play(-code)
            assertFalse("$code", real.busy)
        }
        real.play(ctrl, left, -left)
        assertTrue("Ctrl counts for the next key too", real.busy)
        real.play(-ctrl)
        assertFalse(real.busy)
        real.shift = true
        assertTrue(real.busy)
        real.play(left, -left)
        assertTrue(real.busy)
        real.shift = false
        assertFalse(real.busy)
    }

    /** A key that the phone keeps for itself would press a button of the page or leave it. */
    @Test
    fun enterGoesToThePcHoweverOftenItIsPressed() {
        val real = RealKeys()
        repeat(3) {
            assertEquals(listOf(Input.Key(0x0D, true)), real.press(KeyEvent.KEYCODE_ENTER, '\n'.code, false))
            assertEquals(listOf(Input.Key(0x0D, false)), real.lift(KeyEvent.KEYCODE_ENTER))
        }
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

    @Test
    fun altAndWinOpenNoMenuWhenSomethingElseFollows() {
        for (vk in listOf(Vk.ALT, Vk.WIN)) {
            keys.hold(vk)
            took()
            keys.together(Vk.CTRL, 'C'.code)
            assertEquals("Release +11 +43 -43 -11", took())
            assertEquals(0, keys.held.size)
            keys.hold(vk)
            took()
            keys.drop()
            assertEquals("the keyboard is closed", "Release", took())
            keys.drop()
            assertEquals("", took())
        }
        keys.hold(Vk.CTRL)
        keys.drop()
        assertEquals("+11 -11", took())
    }

    @Test
    fun shortcutsWorkWithTheLettersOfOtherKeyboards() {
        for ((letters, key) in listOf("сСψ" to 'C', "мω" to 'V', "яЯζ" to 'Z', "фα" to 'A', "ыіσ" to 'S', "йЙ" to 'Q', "пγ" to 'G')) for (letter in letters) {
            keys.hold(Vk.CTRL)
            keys.write(listOf(Input.Text("$letter")))
            val code = key.code.toString(16)
            assertEquals("$letter", "+11 +$code -$code -11", took())
        }
        keys.hold(Vk.SHIFT)
        keys.write(listOf(Input.Text("ф")))
        assertEquals("with Shift it is text", "+10 -10 ф", took())
        for (letter in "abzöş1 ") assertNull("$letter", placeOf(letter))
    }

    @Test
    fun actionsAreKeysOrNothing() {
        val forms = mapOf(
            Action.LastWindow to "+12 +9 -9 -12", Action.AllWindows to "+5b +9 -9 -5b", Action.Desktop to "+5b +44 -44 -5b", Action.Start to "+5b -5b",
            Action.Copy to "+11 +43 -43 -11", Action.Paste to "+11 +56 -56 -11", Action.Undo to "+11 +5a -5a -11", Action.Esc to "+1b -1b",
            Action.Enter to "+d -d", Action.Back to "+a6 -a6", Action.NextDesktop to "+11 +5b +27 -27 -5b -11",
            Action.PreviousDesktop to "+11 +5b +25 -25 -5b -11", Action.TaskManager to "+11 +10 +1b -1b -10 -11",
        )
        for (action in Action.entries) {
            assertEquals("$action", action in forms, keys.act(action))
            assertEquals("$action", forms[action].orEmpty(), took())
        }
    }

    /** A program on the PC that waits for these keys must not see anything between them. */
    @Test
    fun ownShortcutsGoDownInOrderAndComeUpTheOtherWayRound() {
        for ((mine, form) in listOf(
            Mine(1, "Notes", setOf(Vk.SHIFT, Vk.CTRL), 'T'.code) to "+11 +10 +54 -54 -10 -11",
            Mine(2, "All", setOf(Vk.WIN, Vk.SHIFT, Vk.ALT, Vk.CTRL), Vk.F1 + 23) to "+11 +12 +10 +5b +87 -87 -5b -10 -12 -11",
            Mine(3, "Script", emptySet(), Vk.F1 + 12) to "+7c -7c",
            Mine(4, "Start", setOf(Vk.WIN)) to "+5b -5b",
            Mine(5, "A key and not the letter", emptySet(), 'A'.code) to "+41 -41",
        )) {
            assertTrue(keys.act(mine))
            assertEquals(form, took())
        }
        keys.hold(Vk.SHIFT)
        keys.act(Mine(1, "Notes", setOf(Vk.CTRL), 'K'.code))
        assertEquals("what was held in the key row comes up first", "+10 -10 +11 +4b -4b -11", took())
    }

    @Test
    fun closingTheKeyboardSendsNothing() {
        keys.free()
        assertEquals("", took())
        keys.hold(Vk.CTRL)
        took()
        keys.free()
        assertEquals("only what was held comes up", "-11", took())
    }

    @Test
    fun theKeyRowIsPulledDownAndNotSideways() {
        assertTrue(closes(0f, 24f))
        assertFalse(closes(0f, 23f))
        assertTrue(closes(-11f, 24f))
        assertFalse("that looks for another key", closes(12f, 24f))
        assertFalse(closes(-80f, 30f))
        assertFalse("upwards", closes(0f, -60f))
    }

    @Test
    fun everyExtraKeyHasSomethingToPress() {
        for (extra in Extra.entries) assertEquals("$extra", extra != Extra.Arrows && extra != Extra.F, extra.vks.isNotEmpty())
        assertEquals(setOf(Extra.Ctrl, Extra.Alt, Extra.Shift, Extra.Win), Extra.entries.filter { it.held }.toSet())
    }
}
