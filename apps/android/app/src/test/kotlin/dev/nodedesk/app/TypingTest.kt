package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

/** A text field on the PC, made of the characters a person sees. */
private class Field {
    val units = mutableListOf<String>()
    var cursor = 0
    var arrows = 0

    fun apply(steps: List<Input>) = steps.forEach { step ->
        when (step) {
            is Input.Text -> split(step.text).forEach { units.add(cursor++, it) }
            is Input.Key -> if (step.down) press(step.vk)
            else -> error("$step")
        }
    }

    private fun press(vk: Int) {
        when (vk) {
            Vk.BACKSPACE -> if (cursor > 0) units.removeAt(--cursor)
            Vk.LEFT -> { arrows++; cursor = (cursor - 1).coerceAtLeast(0) }
            Vk.RIGHT -> { arrows++; cursor = (cursor + 1).coerceAtMost(units.size) }
            Vk.ENTER -> units.add(cursor++, "\n")
            Vk.TAB -> units.add(cursor++, "\t")
            else -> error("key $vk")
        }
    }

    val text get() = units.joinToString("")
}

private val UNITS = listOf(
    "a", "b", "b", "e", " ", ".", "\n", "\t", "ş", "ğ", "ı", "İ", "é", "你", "好", "한",
    "😀", "👩‍💻", "👍", "👍🏽", "❤️", "❤️‍🔥", "1️⃣", "1", "🇹🇷", "🇩🇪", "👨‍👩‍👧",
)

/** Longest first, so that a hand with a skin colour stays one hand. */
private fun split(text: String): List<String> {
    val out = mutableListOf<String>()
    var rest = text
    while (rest.isNotEmpty()) {
        val unit = UNITS.filter { rest.startsWith(it) }.maxByOrNull { it.length } ?: error("unknown: $rest")
        out += unit
        rest = rest.drop(unit.length)
    }
    return out
}

class TypingTest {
    private val typing = Typing()
    private val pc = Field()

    private fun write(text: String, cursor: Int = text.length): List<Input> =
        typing.follow(text, cursor).also(pc::apply).also {
            assertEquals(text, pc.text)
            assertEquals(cursor, pc.units.take(pc.cursor).joinToString("").length)
        }

    private fun press(vk: Int) = listOf(Input.Key(vk, true), Input.Key(vk, false))

    @Test
    fun lettersAreSentOnceWhileAWordGrows() {
        assertEquals(listOf(Input.Text("a")), write("a"))
        assertEquals(listOf(Input.Text("b")), write("ab"))
        assertEquals(emptyList<Input>(), write("ab"))
        assertEquals(listOf(Input.Text(" ")), write("ab "))
    }

    @Test
    fun aSuggestionReplacesOnlyWhatIsDifferent() {
        write("abeb")
        assertEquals(press(Vk.BACKSPACE) + press(Vk.BACKSPACE) + Input.Text("a "), write("aba "))
    }

    @Test
    fun chineseLettersBecomeCharacters() {
        write("a")
        write("a.b.e")
        assertEquals(List(4) { press(Vk.BACKSPACE) }.flatten() + Input.Text("你好"), write("a你好"))
    }

    @Test
    fun chineseAndJapaneseKeyboardsWriteInSteps() {
        val steps = listOf("zh-CN", "zh", "ja-JP", "yue-Hant-HK", "ZH-TW")
        for (tag in steps) assertTrue(tag, writesInSteps(tag, "", "en"))
        assertTrue("older keyboards", writesInSteps("", "zh_CN", "en"))
        assertTrue("it says nothing, so the phone counts", writesInSteps("", "", "ja"))
        for (tag in listOf("en-US", "tr", "ko-KR", "zu")) assertFalse(tag, writesInSteps(tag, "zh_CN", "zh"))
        assertFalse(writesInSteps("", "", "de"))
    }

    @Test
    fun anEmojiGoesWithOnePress() {
        for (emoji in listOf("😀", "👩‍💻", "👍🏽", "❤️‍🔥", "1️⃣", "🇹🇷")) {
            write("a$emoji")
            assertEquals(emoji, press(Vk.BACKSPACE), write("a"))
        }
        write("🇹🇷🇩🇪")
        assertEquals(press(Vk.BACKSPACE), write("🇹🇷"))
        write("👍")
        assertEquals("a colour changes the whole hand", press(Vk.BACKSPACE) + Input.Text("👍🏽"), write("👍🏽"))
    }

    @Test
    fun aFullStopAfterTwoSpacesNeedsNoArrowKeys() {
        write("ab ")
        assertEquals(press(Vk.BACKSPACE) + Input.Text(". "), write("ab. "))
        assertEquals(0, pc.arrows)
    }

    @Test
    fun theCursorMovesWithArrowKeys() {
        write("ab你😀")
        assertEquals(press(Vk.LEFT) + press(Vk.LEFT), write("ab你😀", 2))
        assertEquals(listOf(Input.Text("e")), write("abe你😀", 3))
        assertEquals(press(Vk.BACKSPACE), write("ab你😀", 2))
        assertEquals(press(Vk.RIGHT), write("ab你😀", 3))
    }

    @Test
    fun arrowKeysGoTheOtherWayInArabicText() {
        typing.follow("مرحبا بك", 8)
        assertEquals(List(3) { press(Vk.RIGHT) }.flatten(), typing.follow("مرحبا بك", 5))
        assertEquals(press(Vk.LEFT), typing.follow("مرحبا بك", 6))
    }

    @Test
    fun enterAndTabAreKeys() {
        assertEquals(listOf(Input.Text("a")) + press(Vk.TAB) + Input.Text("b") + press(Vk.ENTER), write("a\tb\n"))
        assertEquals(listOf(Input.Text("e")), write("a\tb\ne"))
        assertEquals(press(Vk.BACKSPACE) + press(Vk.BACKSPACE), write("a\tb"))
    }

    @Test
    fun halfAnEmojiIsNeverSent() {
        assertEquals(listOf(Input.Text("a")), typing.follow("a\uD83D", 2))
        assertEquals(listOf(Input.Text("😀")), typing.follow("a😀", 3))
        assertEquals(press(Vk.BACKSPACE), typing.follow("a\uD83D", 2))
    }

    @Test
    fun accentsAreOneStepForArrowsAndTwoForBackspace() {
        typing.follow("ae\u0301", 3)
        assertEquals(press(Vk.LEFT), typing.follow("ae\u0301", 1))
        typing.follow("ae\u0301", 3)
        assertEquals(press(Vk.BACKSPACE) + press(Vk.BACKSPACE), typing.follow("a", 1))
    }

    /** Whatever a keyboard does, the PC ends up with the same text and the same cursor. */
    @Test
    fun noLetterIsLostOrDoubled() {
        val random = Random(7)
        repeat(400) {
            val typing = Typing()
            val pc = Field()
            val text = mutableListOf<String>()
            var cursor = 0
            var composing = 0 // so many characters before the cursor are not final yet
            repeat(60) {
                val some = { most: Int -> List(random.nextInt(most + 1)) { UNITS[random.nextInt(UNITS.size)] } }
                when (random.nextInt(6)) {
                    0, 1 -> { // the word being written changes
                        repeat(composing) { text.removeAt(--cursor) }
                        val new = some(5)
                        text.addAll(cursor, new)
                        cursor += new.size
                        composing = new.size
                    }
                    2 -> { // a suggestion and a space
                        repeat(composing) { text.removeAt(--cursor) }
                        val new = some(3) + " "
                        text.addAll(cursor, new)
                        cursor += new.size
                        composing = 0
                    }
                    3 -> { // Backspace
                        repeat(min(cursor, 1 + random.nextInt(3))) { text.removeAt(--cursor) }
                        composing = 0
                    }
                    4 -> { // something behind the cursor
                        if (cursor < text.size) text.removeAt(cursor)
                    }
                    else -> {
                        cursor = random.nextInt(text.size + 1)
                        composing = 0
                    }
                }
                // Two flags side by side would be read as other flags. No keyboard writes half a flag.
                val whole = text.joinToString("")
                pc.apply(typing.follow(whole, text.take(cursor).joinToString("").length))
                assertEquals(whole, pc.text)
                assertEquals(text.take(cursor).joinToString("").length, pc.units.take(pc.cursor).joinToString("").length)
                if (random.nextInt(20) == 0) {
                    typing.forget()
                    text.clear()
                    cursor = 0
                    composing = 0
                    pc.units.clear()
                    pc.cursor = 0
                }
            }
        }
    }

    private fun min(a: Int, b: Int) = if (a < b) a else b
}
