package dev.nodedesk.app

import java.text.Bidi
import kotlin.math.min

/**
 * The text that the phone's keyboard has written so far. A keyboard changes its
 * text all the time: it completes words, corrects them or turns them into other
 * characters. The PC gets the same changes as Backspace, arrow keys and text.
 */
class Typing {
    /** What the PC has. */
    private var text = ""
    private var cursor = 0

    /** What the PC has to do so that it has `newText` with the cursor at `newCursor`. */
    fun follow(newText: String, newCursor: Int): List<Input> {
        val old = text
        val new = whole(newText)
        val to = whole(newText.take(newCursor)).length
        // The part behind the cursor usually stays. Arrow keys do other things
        // in some programs, so they are only used when the cursor really moves.
        var tail = 0
        val behind = min(old.length - cursor, new.length - to)
        while (tail < behind && old[old.length - 1 - tail] == new[new.length - 1 - tail]) tail++
        while (!(stops(old, old.length - tail) && stops(new, new.length - tail))) tail--
        var head = 0
        val shared = min(old.length, new.length) - tail
        while (head < shared && old[head] == new[head]) head++
        while (!(stops(old, head) && stops(new, head))) head--

        val steps = mutableListOf<Input>()
        steps.go(old, cursor, old.length - tail)
        repeat((head until old.length - tail).count { stops(old, it) }) { steps.press(Vk.BACKSPACE) }
        steps.write(new.substring(head, new.length - tail))
        steps.go(new, new.length - tail, to)
        text = new
        cursor = to
        return steps
    }

    fun forget() {
        text = ""
        cursor = 0
    }
}

private fun MutableList<Input>.press(vk: Int) {
    add(Input.Key(vk, true))
    add(Input.Key(vk, false))
}

private fun MutableList<Input>.go(text: String, from: Int, to: Int) {
    if (from == to) return
    val way = min(from, to) until maxOf(from, to)
    // Lines in Arabic and Hebrew begin at the right.
    val left = (to < from) == Bidi(text, Bidi.DIRECTION_DEFAULT_LEFT_TO_RIGHT).baseIsLeftToRight()
    repeat(way.count { stops(text, it) && !isMark(text, it) }) { press(if (left) Vk.LEFT else Vk.RIGHT) }
}

private fun MutableList<Input>.write(text: String) {
    var from = 0
    for ((n, character) in text.withIndex()) {
        val vk = when (character) {
            '\n' -> Vk.ENTER
            '\t' -> Vk.TAB
            else -> continue
        }
        if (n > from) add(Input.Text(text.substring(from, n)))
        press(vk)
        from = n + 1
    }
    if (from < text.length) add(Input.Text(text.substring(from)))
}

/** Half characters cannot be sent. A keyboard that deletes half an emoji leaves one behind. */
private fun whole(text: String): String {
    val half = { n: Int ->
        when {
            text[n].isHighSurrogate() -> text.getOrNull(n + 1)?.isLowSurrogate() != true
            text[n].isLowSurrogate() -> text.getOrNull(n - 1)?.isHighSurrogate() != true
            else -> text[n] == '\r'
        }
    }
    return if (text.indices.none(half)) text else text.filterIndexed { n, _ -> !half(n) }
}

private fun isFlag(point: Int) = point in 0x1F1E6..0x1F1FF

/** Accents and vowels that belong to the letter before. Arrow keys skip them, Backspace does not. */
private fun isMark(text: String, at: Int) = when (Character.getType(text.codePointAt(at)).toByte()) {
    Character.NON_SPACING_MARK, Character.ENCLOSING_MARK, Character.COMBINING_SPACING_MARK -> at > 0
    else -> false
}

/** Backspace can stop here. It takes an emoji of several characters at once. */
private fun stops(text: String, at: Int): Boolean {
    if (at <= 0 || at >= text.length) return true
    if (text[at].isLowSurrogate()) return false
    val before = text.codePointBefore(at)
    val after = text.codePointAt(at)
    return when {
        after in 0xFE00..0xFE0F || after == 0x20E3 -> false // how the character looks
        after in 0x1F3FB..0x1F3FF || after in 0xE0020..0xE007F -> false // skin colour, flags of regions
        after == 0x200D -> before < 0x2190 // joins emoji. Some scripts use it between letters.
        before == 0x200D -> after < 0x2190
        isFlag(before) && isFlag(after) -> {
            // Two letters make one flag.
            var letters = 0
            var n = at
            while (n > 0 && isFlag(text.codePointBefore(n))) {
                letters++
                n -= 2
            }
            letters % 2 == 0
        }
        else -> true
    }
}
