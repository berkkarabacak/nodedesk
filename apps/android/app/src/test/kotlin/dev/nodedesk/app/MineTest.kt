package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

/** Shortcuts that people make themselves. */
class MineTest {
    private val saved = FakePreferences()
    private val choices get() = Choices(saved)
    private val notes = Mine(name = "Notes", held = setOf(Vk.CTRL, Vk.ALT), key = 'K'.code)

    private val texts = DocumentBuilderFactory.newInstance().newDocumentBuilder()
        .parse(File("src/main/res/values/strings.xml")).getElementsByTagName("string")
        .let { all -> (0 until all.length).map { all.item(it) as Element }.associate { it.getAttribute("name") to it.textContent } }
    private val names = R.string::class.java.fields.associate { it.getInt(null) to it.name }
    private val text = Texts { id, with -> String.format(texts.getValue(names.getValue(id)), *with) }

    // Which ones there can be

    @Test
    fun aShortcutNeedsAKeyOrOnlyTheWindowsKey() {
        assertEquals(R.string.mine_no_key, Mine().wrong)
        assertEquals(R.string.mine_no_key, Mine(held = setOf(Vk.CTRL, Vk.SHIFT)).wrong)
        assertEquals(R.string.mine_no_key, Mine(held = setOf(Vk.CTRL, Vk.WIN)).wrong)
        assertNull(Mine(held = setOf(Vk.WIN)).wrong)
        assertNull(Mine(key = Vk.F1 + 12).wrong)
        assertNull(notes.wrong)
    }

    @Test
    fun whatWindowsRefusesAndWhatWouldLockThePersonOutIsNotPossible() {
        assertEquals(R.string.mine_no_delete, Mine(held = setOf(Vk.CTRL, Vk.ALT), key = Vk.DELETE).wrong)
        assertEquals(R.string.mine_no_delete, Mine(held = setOf(Vk.CTRL, Vk.ALT, Vk.SHIFT), key = Vk.DELETE).wrong)
        assertNull(Mine(held = setOf(Vk.CTRL, Vk.SHIFT), key = Vk.DELETE).wrong)
        assertEquals(R.string.mine_no_lock, Mine(held = setOf(Vk.WIN), key = 'L'.code).wrong)
        assertNull(Mine(held = setOf(Vk.CTRL), key = 'L'.code).wrong)
    }

    @Test
    fun everyKeyIsThereOnceAndHasAName() {
        val all = KEYS.flatMap { it.vks }
        assertEquals(all.distinct(), all)
        assertEquals("letters, numbers, F keys and the others", 26 + 10 + 24 + 21, all.size)
        assertEquals((0x7C..0x87).toList(), KEYS.single { it.about != null }.vks)
        assertEquals("no two have the same name", all.size, all.map(text::key).distinct().size)
        assertTrue(all.none { it in HOLDS_DOWN })
    }

    // What people read

    @Test
    fun theKeysAreWrittenAsPeopleSayThem() {
        assertEquals("Ctrl + Shift + T", text.keys(Mine(held = setOf(Vk.SHIFT, Vk.CTRL), key = 'T'.code)))
        assertEquals("Ctrl + Alt + Shift + Win + F24", text.keys(Mine(held = HOLDS_DOWN.keys, key = Vk.F1 + 23)))
        assertEquals("Win", text.keys(Mine(held = setOf(Vk.WIN))))
        assertEquals("", text.keys(Mine()))
        assertEquals(listOf("7", "F1", "F12", "F13", "Page up", "Plus", "Point"), listOf('7'.code, Vk.F1, Vk.F1 + 11, Vk.F1 + 12, Vk.PAGE_UP, 0xBB, 0xBE).map(text::key))
    }

    @Test
    fun aGestureSaysTheNameAndTheKeys() {
        assertEquals("Notes · Ctrl + Alt + K", text.does(notes))
        assertEquals("Next desktop", text.does(Action.NextDesktop))
        assertEquals("Nothing", text.does(null))
        val four = Mine(held = HOLDS_DOWN.keys, key = 'K'.code)
        for (mine in listOf(notes, four)) assertEquals("without a name of its own", text.keys(mine), text.does(mine.copy(name = text.usual(mine))))
        for (key in KEYS.flatMap { it.vks }) for (held in listOf(HOLDS_DOWN.keys, setOf(Vk.CTRL, Vk.ALT))) {
            val usual = text.usual(four.copy(held = held, key = key))
            assertTrue(usual.length <= LONGEST)
            val mine = Mine(1, usual, held, key)
            if (mine.wrong == null) assertEquals("it is still called like its keys after a restart", listOf(mine), mineOf(json(listOf(mine))))
        }
    }

    @Test
    fun aNameIsOneShortLine() {
        assertEquals("Ab", name("A\n\u0000b"))
        assertEquals("a".repeat(LONGEST), name("a".repeat(100)))
        val smile = "\uD83D\uDE00"
        assertEquals("nothing is cut in half", smile.repeat(LONGEST), name(smile.repeat(40)))
        assertEquals("", name("\uD83D"))
        assertEquals("nothing that nobody can see", "Ab", name("A\u200B\u202E\u2028b\uFEFF"))
        val family = "\uD83D\uDC68\u200D\uD83D\uDC67"
        assertEquals(family, name(family))
    }

    @Test
    fun aButtonHasTheNameOrItsFirstLetters() {
        for ((name, short) in listOf(
            "Notes" to "Notes", "F13" to "F13", "New window" to "Nw", "Screenshot" to "Scre", "One two three four" to "Ott", "Ctrl + Alt + K" to "K",
            "Ctrl+Alt+Shift+Win+F13" to "F13", "C++" to "C++", "\uD83D\uDE00 on the left" to "\uD83D\uDE00ot", "a" to "a",
        )) assertEquals(name, short, letters(name))
        for (code in 32..0x2FF) assertTrue("$code", letters(code.toChar().toString().repeat(LONGEST)).length <= 5)
    }

    // Keeping them

    @Test
    fun everyGestureAndTheRoundButtonCanUseOne() {
        val now = choices
        val mine = now.keep(notes)!!
        assertEquals(notes.copy(id = 1), mine)
        for (touchpad in listOf(false, true)) for (gesture in Gesture.entries) now.action(touchpad, gesture, mine)
        now.shortcuts(listOf(mine, Tool.Keyboard))
        val later = choices
        assertEquals(listOf(mine), later.mine)
        for (touchpad in listOf(false, true)) assertEquals(Gesture.entries.associateWith { mine }, later.actions(touchpad))
        assertEquals(listOf(mine, Tool.Keyboard), later.shortcuts)
        assertTrue(later.uses(mine))
    }

    @Test
    fun aChangeCountsEverywhereAtOnce() {
        val now = choices
        val mine = now.keep(notes)!!
        now.action(true, Gesture.Up, mine)
        val other = now.keep(mine.copy(name = "Build", key = 'B'.code))!!
        assertEquals(listOf(other), now.mine)
        assertEquals(other, now.actions(true)[Gesture.Up])
        assertEquals(other, choices.actions(true)[Gesture.Up])
    }

    @Test
    fun deletingOneGivesItsPlacesBack() {
        val now = choices
        val (one, other) = now.keep(notes)!! to now.keep(notes.copy(name = "Build"))!!
        now.action(true, Gesture.Left, one)
        now.action(false, Gesture.TwoLeft, one)
        now.action(false, Gesture.Up, other)
        now.shortcuts(listOf(Tool.Paste, one, other))
        now.drop(one)
        for (it in listOf(now, choices)) {
            assertEquals(FIRST, it.actions(true))
            assertEquals(FIRST + (Gesture.Up to other), it.actions(false))
            assertEquals(listOf(Tool.Paste, other), it.shortcuts)
            assertFalse(it.uses(one))
        }
        val new = now.keep(notes.copy(name = "New"))!!
        assertFalse("a new one does not get the places of the old one", now.uses(new))
    }

    @Test
    fun thereAreTwentyAtMost() {
        val now = choices
        repeat(MOST_MINE) { assertNotNull(now.keep(notes.copy(name = "$it"))) }
        assertNull(now.keep(notes))
        assertEquals("a change is always possible", "x", now.keep(now.mine[7].copy(name = "x"))?.name)
        assertEquals(MOST_MINE, choices.mine.size)
        assertEquals(MOST_MINE, choices.mine.map { it.id }.distinct().size)
    }

    @Test
    fun strangeNamesComeBackAsTheyWere() {
        val all = listOf("a,b=c", "\"quoted\" \\ {}", "\uD83D\uDE00 Şık", "</string>").map { choices.keep(notes.copy(name = it))!! }
        assertEquals(all, choices.mine)
    }

    // What is damaged, and other versions

    @Test
    fun aDamagedListLosesOnlyWhatIsDamaged() {
        fun read(json: String) = Choices(FakePreferences().apply { map += "mine" to json }).mine.map { it.id }
        val good = """{"id":3,"name":"Notes","keys":[17,75]}"""
        for (json in listOf("", "[", "{}", "null", "7", "[]", "[null,7,\"a\",[]]")) assertEquals(json, emptyList<Int>(), read(json))
        for (bad in listOf(
            "{}", """{"id":1}""", """{"id":0,"name":"a","keys":[75]}""", """{"id":1,"name":" ","keys":[75]}""", """{"id":1,"name":"a","keys":[]}""",
            """{"id":1,"name":"a","keys":[17]}""", """{"id":1,"name":"a","keys":[75,76]}""", """{"id":1,"name":"a","keys":[17,255]}""",
            """{"id":1,"name":"a","keys":["x"]}""", """{"id":1,"name":"a","keys":[17,18,46]}""", """{"id":1,"name":"a","keys":[91,76]}""",
            """{"id":3,"name":"twice","keys":[75]}""",
        )) assertEquals(bad, listOf(3), read("[$good,$bad]"))
        assertEquals(MOST_MINE, read((1..30).joinToString(",", "[", "]") { """{"id":$it,"name":"a","keys":[75]}""" }).size)
        saved.map += mapOf("mine" to 5, "touchActions" to "Hold=Own1", "shortcuts" to "Own1,Paste")
        assertEquals(FIRST, choices.actions(false))
        assertEquals(listOf(Tool.Paste), choices.shortcuts)
    }

    /** How versions before this one read what is saved: a name that they do not know is skipped. */
    @Test
    fun olderVersionsSkipWhatTheyDoNotKnow() {
        val now = choices
        val mine = now.keep(notes)!!
        now.action(true, Gesture.TwoLeft, mine)
        now.action(true, Gesture.Hold, mine)
        now.action(true, Gesture.Down, Action.Copy)
        now.shortcuts(listOf(mine, Tool.Paste))
        val gestures = setOf("Hold", "TwoTap", "ThreeTap", "Left", "Right", "Up", "Down")
        val actions = Action.entries.map { it.name } - setOf("NextDesktop", "PreviousDesktop", "TaskManager", "Sideways")
        val pairs = (saved.map["padActions"] as String).split(',').map { it.substringBefore('=') to it.substringAfter('=', "") }
        assertEquals(listOf("Down" to "Copy"), pairs.filter { (gesture, action) -> gesture in gestures && action in actions })
        assertEquals(listOf("Paste"), (saved.map["shortcuts"] as String).split(',').filter { word -> Tool.entries.any { it.name == word } })
        assertTrue("no name of an action looks like that", Action.entries.none { it.name.startsWith("Own") } && Tool.entries.none { it.name.startsWith("Own") })
    }

    @Test
    fun whoeverHasChosenSomethingKeepsItAndTheOthersGetTheNewStart() {
        saved.map += mapOf("padActions" to "Left=Copy", "touchActions" to "Down=Desktop")
        assertEquals(FIRST + (Gesture.Left to Action.Copy), choices.actions(true))
        assertEquals(Action.NextDesktop, choices.actions(false)[Gesture.Left])
        assertEquals(Action.PreviousDesktop, choices.actions(false)[Gesture.Right])
        choices.action(false, Gesture.Left, Action.LastWindow)
        assertEquals("that can still be chosen", Action.LastWindow, choices.actions(false)[Gesture.Left])
    }

    @Test
    fun onlyTwoFingersToTheSideCanScrollSideways() {
        assertEquals(setOf(Gesture.TwoLeft, Gesture.TwoRight), Gesture.entries.filter { it.takes(Action.Sideways) }.toSet())
        saved.map += "padActions" to "Up=Sideways,TwoLeft=Nothing"
        assertEquals(FIRST + (Gesture.TwoLeft to Action.Nothing), choices.actions(true))
        for (gesture in Gesture.entries) assertTrue(gesture.takes(gesture.first) && gesture.takes(notes))
    }

    @Test
    fun aNameNeverGetsIntoALog() {
        val mine = notes.copy(id = 4)
        assertFalse("Notes" in "$mine ${FIRST + (Gesture.Up to mine)} ${listOf(mine)}")
    }

    @Test
    fun aGestureLeadsToOnePcInBothModes() {
        val now = choices
        val (odin, other) = ToPc("ab12", "Odin") to ToPc("cd34", "Other")
        now.pcs = listOf(odin, other)
        now.gesture(odin, Gesture.Down)
        assertEquals(listOf(Gesture.Down), now.gestures(odin))
        assertEquals(listOf(odin, odin), listOf(true, false).map { now.actions(it)[Gesture.Down] })
        now.gesture(odin, Gesture.ThreeTap)
        assertEquals("only one leads there", listOf(Gesture.ThreeTap), now.gestures(odin))
        now.gesture(Action.NextPc, Gesture.ThreeTap)
        assertEquals(emptyList<Gesture>(), now.gestures(odin))
        now.gesture(Action.NextPc, null)
        assertEquals("as at first", FIRST, now.actions(true))
        now.gesture(other, Gesture.Up)
        now.shortcuts(listOf(Tool.Keyboard, other))

        val later = choices
        assertEquals("nothing leads to a PC that nobody knows yet", Action.AllWindows to listOf<Knob>(Tool.Keyboard), later.actions(true)[Gesture.Up] to later.shortcuts)
        later.pcs = listOf(odin, other.copy(name = "New name"))
        assertEquals("the name may change", "New name", (later.actions(false)[Gesture.Up] as ToPc).name)
        assertEquals(listOf(Tool.Keyboard, ToPc("cd34", "New name")), later.shortcuts)
    }
}
