package dev.nodedesk.app

import androidx.annotation.StringRes
import org.json.JSONArray
import org.json.JSONObject
import java.text.BreakIterator

// Shortcuts that people make themselves. Their names are only in the account of the person: neither the PC that is used nor a log ever gets one.

const val MOST_MINE = 20

/** So many characters a name has at most. */
const val LONGEST = 24

/** What stays down while the key is pressed, in the order in which it goes down. */
val HOLDS_DOWN = linkedMapOf(Vk.CTRL to R.string.key_ctrl, Vk.ALT to R.string.key_alt, Vk.SHIFT to R.string.key_shift, Vk.WIN to R.string.key_win)

/** Keys with a name. [id] counts from 1, and 0 is one that was not saved yet. The Windows key can be alone, so there may be no other [key]. */
data class Mine(val id: Int = 0, val name: String = "", val held: Set<Int> = emptySet(), val key: Int? = null) : Deed, Knob {
    /** Nothing else has a name like this, so older versions skip it. */
    override val saved get() = "Own$id"
    override val called get() = Words(R.string.own, name)

    /** In the order in which they go down. They come up the other way round. */
    val vks get() = HOLDS_DOWN.keys.filter { it in held } + listOfNotNull(key)

    /** Why the PC could not do anything with it, or `null`. The helper on the PC may not press the last two either. */
    @get:StringRes
    val wrong get() = when {
        key == null && held != setOf(Vk.WIN) -> R.string.mine_no_key
        key == Vk.DELETE && Vk.CTRL in held && Vk.ALT in held -> R.string.mine_no_delete
        key == 'L'.code && Vk.WIN in held -> R.string.mine_no_lock
        else -> null
    }

    override fun toString() = saved
}

private const val F13 = Vk.F1 + 12
private const val F24 = Vk.F1 + 23

/** Keys that are no letter, no number and no F key. These lie on the same number whatever language the keyboard of the PC has. */
private val OTHERS = linkedMapOf(
    Vk.LEFT to R.string.key_left, Vk.RIGHT to R.string.key_right, Vk.UP to R.string.key_up, Vk.DOWN to R.string.key_down,
    Vk.ESC to R.string.key_esc, Vk.TAB to R.string.key_tab, Vk.ENTER to R.string.key_enter, Vk.SPACE to R.string.key_space,
    Vk.DELETE to R.string.key_delete_long, Vk.BACKSPACE to R.string.key_backspace, Vk.INSERT to R.string.key_insert_long,
    Vk.HOME to R.string.key_home, Vk.END to R.string.key_end, Vk.PAGE_UP to R.string.key_page_up_long, Vk.PAGE_DOWN to R.string.key_page_down_long,
    Vk.PRINT to R.string.key_print_long, 0x13 to R.string.key_pause,
    0xBB to R.string.key_plus, 0xBD to R.string.key_minus, 0xBC to R.string.key_comma, 0xBE to R.string.key_point,
)

/** Keys that stand together on the page where one is chosen. */
class Keys(@param:StringRes val title: Int, val vks: List<Int>, @param:StringRes val about: Int? = null)

val KEYS = listOf(
    Keys(R.string.keys_letters, ('A'..'Z').map { it.code }),
    Keys(R.string.keys_numbers, ('0'..'9').map { it.code }),
    Keys(R.string.keys_f, (Vk.F1 until F13).toList()),
    Keys(R.string.keys_scripts, (F13..F24).toList(), R.string.keys_scripts_text),
    Keys(R.string.keys_others, OTHERS.keys.toList()),
)
private val KNOWN = KEYS.flatMap { it.vks }.toSet()

fun Texts.key(vk: Int): String = (HOLDS_DOWN[vk] ?: OTHERS[vk])?.let { this(it) }
    ?: if (vk in Vk.F1..F24) this(R.string.key_f, vk - Vk.F1 + 1) else vk.toChar().toString()

/** For example "Ctrl + Shift + T". */
fun Texts.keys(mine: Mine) = mine.vks.joinToString(" + ") { key(it) }

/** What it is called without a name of its own. */
fun Texts.usual(mine: Mine) = keys(mine).let { if (it.length <= LONGEST) it else name(it.replace(" ", "")).trim() }

/** What it is called and which keys it presses. */
fun Texts.whole(mine: Mine) = if (mine.name == usual(mine)) keys(mine) else "${mine.name} · ${keys(mine)}"

/** One line of whole characters, not longer than a name can be. What is copied from elsewhere can have anything in it. */
fun name(text: String) = buildString {
    text.codePoints().toArray().filter(::shown).take(LONGEST).forEach(::appendCodePoint)
}

/** Nothing that ends the line, turns the direction of the text around it, or cannot be seen. Two of those join letters and emoji. */
private fun shown(char: Int) = when (Character.getType(char).toByte()) {
    Character.CONTROL, Character.SURROGATE, Character.LINE_SEPARATOR, Character.PARAGRAPH_SEPARATOR -> false
    Character.FORMAT -> char == 0x200C || char == 0x200D || char in 0xE0020..0xE007F
    else -> true
}

/** What fits on a button: the whole name, or how its words begin, or its first letters. */
fun letters(name: String): String {
    // One that is called like its keys is known by the last of them.
    val last = name.substringAfterLast('+').trim().ifEmpty { name }
    val all = characters(last)
    if (all.size <= 5) return last
    val words = last.split(' ').filter { it.isNotEmpty() }
    return if (words.size > 1) words.take(3).joinToString("") { characters(it).first() } else all.take(4).joinToString("")
}

/** As people count them: an emoji or a letter with an accent is one. */
private fun characters(text: String): List<String> {
    val ends = BreakIterator.getCharacterInstance().apply { setText(text) }
    return generateSequence(ends.first()) { ends.next().takeIf { it != BreakIterator.DONE } }.zipWithNext(text::substring).toList()
}

fun json(all: List<Mine>) = JSONArray(all.map { JSONObject().put("id", it.id).put("name", it.name).put("keys", JSONArray(it.vks)) }).toString()

/** One that is damaged is left out, and so is one with keys that this version does not know. */
fun mineOf(json: String): List<Mine> {
    val all = JSONArray(json)
    return (0 until all.length()).mapNotNull { n -> all.optJSONObject(n)?.let(::one) }.distinctBy { it.id }.take(MOST_MINE)
}

private fun one(it: JSONObject): Mine? {
    val list = it.optJSONArray("keys") ?: return null
    val (held, keys) = (0 until list.length()).map { n -> list.optInt(n) }.partition { vk -> vk in HOLDS_DOWN }
    if (keys.size > 1 || !KNOWN.containsAll(keys)) return null
    return Mine(it.optInt("id"), name(it.optString("name")).trim(), held.toSet(), keys.firstOrNull())
        .takeIf { mine -> mine.id > 0 && mine.name.isNotEmpty() && mine.wrong == null }
}
