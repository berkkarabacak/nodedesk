package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Test
import org.w3c.dom.Element
import java.io.File
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import javax.xml.parsers.DocumentBuilderFactory

class WordsTest {
    /** The table "What people see" in the contract, as far as it is about phones: when, and which sentence. */
    private val contract = File("../../../docs/one-app.md").readText()
        .substringAfter("## What people see").substringAfter("| --- | --- |\n").lineSequence()
        .takeWhile { it.startsWith("|") }.map { it.trim('|', ' ').replace("`", "").split(" | ") }
        .filterNot { (at) -> at.endsWith(", PC") || at.endsWith("message of Windows") }
        .associate { (at, says) -> at.removeSuffix(", phone") to says.substringAfter(" Phone: ") }

    private val texts = DocumentBuilderFactory.newInstance().newDocumentBuilder()
        .parse(File("src/main/res/values/strings.xml")).getElementsByTagName("string")
        .let { all -> (0 until all.length).map { all.item(it) as Element }.associate { it.getAttribute("name") to it.textContent } }
    private val names = R.string::class.java.fields.associate { it.getInt(null) to it.name }

    private fun says(id: Int, name: String = "{pc}") = texts.getValue(names.getValue(id)).replace("%s", name)
    private val Enum<*>.wire get() = name.replaceFirstChar(Char::lowercase)

    @Test
    fun everySentenceIsTheOneOfTheContract() {
        val remote = Remote("a", "Office")
        val app = buildMap {
            put("signed out", says(R.string.sign_in_text))
            put("the button", says(R.string.sign_in))
            put("opening", says(R.string.signing_in))
            for (problem in Problem.entries) put("problem: ${problem.wire}", says(words(problem)))
            put("changed: failed", says(R.string.failed))
            for (here in Here.entries) put("here: ${here.wire}", says(words(here)))
            put("no other device", says(R.string.no_pc) + " " + says(R.string.no_pc_text))
            put("before removing", says(R.string.remove_title, "{name}") + " " + says(R.string.remove_text, "{name}"))
            for (why in Why.entries) put("ended: ${why.wire}", if (why == Why.Closed) "(nothing, back to the list)" else says(words(why)))
            for (state in listOf(LinkState.Connecting, LinkState.Reconnecting)) put(state.wire, says(sentence(remote.apply { link = state })))
            remote.link = LinkState.Connected
            for (state in listOf(ScreenState.Locked, ScreenState.Off)) put("screen: ${state.wire}", says(sentence(remote.apply { screen = state })))
        }
        assertEquals(contract.toSortedMap().entries.joinToString("\n"), app.toSortedMap().entries.joinToString("\n"))
    }

    @Test
    fun timesAreWrittenTheWayPeopleSayThem() {
        val zone = ZoneId.of("Europe/Istanbul")
        val now = ZonedDateTime.of(2026, 12, 23, 9, 30, 0, 0, zone)
        fun before(seconds: Long) = ago(now.toEpochSecond() - seconds, now.toEpochSecond(), zone)
        assertEquals(Ago.Now, before(59))
        assertEquals("a clock that went backwards", Ago.Now, before(-500))
        assertEquals(Ago.Minutes(1), before(60))
        assertEquals(Ago.Minutes(59), before(3599))
        assertEquals(Ago.Hours(9), before(9 * 3600))
        assertEquals("last evening", Ago.Yesterday, before(10 * 3600))
        assertEquals(Ago.Yesterday, before(33 * 3600))
        assertEquals(Ago.On(LocalDate.of(2026, 12, 21), true), before(34 * 3600))
        assertEquals(Ago.On(LocalDate.of(2025, 12, 23), false), before(365 * 24 * 3600))
    }
}
