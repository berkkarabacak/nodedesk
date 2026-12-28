package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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
        .filterNot { (at) -> at.endsWith(", PC") || ", message of Windows" in at }
        .associate { (at, says) -> at.removeSuffix(", phone") to says.substringAfter(" Phone: ") }

    private val texts = DocumentBuilderFactory.newInstance().newDocumentBuilder()
        .parse(File("src/main/res/values/strings.xml")).getElementsByTagName("string")
        .let { all -> (0 until all.length).map { all.item(it) as Element }.associate { it.getAttribute("name") to it.textContent } }
    private val names = R.string::class.java.fields.associate { it.getInt(null) to it.name }

    private fun says(id: Int, name: String = "{pc}") = texts.getValue(names.getValue(id)).replace("%s", name)
    private fun says(words: Words) = String.format(texts.getValue(names.getValue(words.id)), *words.about)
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
            fun pc(here: Here?, seen: Long?) = says(status(Device("a", "PC", true, null, here, null, seen), network = true, internet = true)!!.id, "{time}")
            put("here: no, seen before", pc(Here.No, 5))
            put("here: null, seen before", pc(null, 5))
            put("here: null, never seen", pc(null, null))
            put("no other device", says(R.string.no_pc) + " " + says(R.string.no_pc_text))
            put("before removing", says(R.string.remove_title, "{name}") + " " + says(R.string.remove_text, "{name}"))
            for (why in Why.entries) put("ended: ${why.wire}", if (why == Why.Closed) "(nothing, back to the list)" else says(words(why)))
            for (state in listOf(LinkState.Connecting, LinkState.Reconnecting)) put(state.wire, says(sentence(remote.apply { link = state })))
            remote.link = LinkState.Connected
            for (state in listOf(ScreenState.Locked, ScreenState.Off)) put("screen: ${state.wire}", says(sentence(remote.apply { screen = state })))
            put("microphone: before Android asks", "${says(R.string.microphone_ask)} With the buttons ${says(R.string.microphone_yes)} and ${says(R.string.microphone_no)}")
            put("microphone: on", "${says(R.string.microphone_on)}. ${says(R.string.microphone_on_text)} With the button ${says(R.string.microphone_turn_off)}")
            put("microphone: off", says(R.string.notice_microphone_off))
            put("microphone: failed", says(R.string.notice_microphone_failed))
            put("microphone: not allowed", says(R.string.notice_microphone_refused))
            put("microphone: missing on the PC", says(R.string.notice_microphone_missing))
            for (state in HelperState.entries) put("helper: ${state.wire}", says(words(state, "{pc}")))
            put("admin", says(R.string.notice_admin))
            put("admin: all", says(R.string.notice_admin_all))
            fun files(state: Going, why: Trouble? = null, count: Int = 1) = Job.entries.map {
                says(words(Event.Files(it, state, "{name}", 7, count, 0, 0, why), "{pc}")).replace("7", "{nth}").replace("9", "{count}")
            }
            fun offer(count: Int, folders: Boolean) = Event.Offer(1, List(count) { Listed("{name}", 0) }, folders, more = true)
            val (one, some) = listOf(1, 9).map { says(words(offer(it, false))!!).replace("0 bytes", "{size}").replace("9", "{count}") }
            put("an offer of files", "$one. For several: $some. With the buttons ${says(R.string.save)} and ${says(R.string.dismiss)}")
            put("a folder in it", says(missing(offer(0, true))!!))
            put("more than $MAX_FILES", says(missing(offer(1, false))!!))
            put("files: moving", files(Going.Moving).joinToString(" or ") + " For several: " + files(Going.Moving, count = 9)[0])
            val many = files(Going.Done, count = 9).map { it.substringBefore(" in ") }.distinct().single()
            put("files: done", files(Going.Done).joinToString(" or ") + " For several: $many in …")
            for (why in Trouble.entries) put(
                "files: ${why.wire}", if (why == Trouble.Cancelled) "(nothing)" else files(Going.Failed, why).distinct().joinToString(" or "),
            )
        }
        assertEquals(contract.toSortedMap().entries.joinToString("\n"), app.toSortedMap().entries.joinToString("\n"))
    }

    /** `%d` would write the digits of the phone's language into an English sentence. */
    @Test
    fun numbersInSentencesAreWrittenByTheApp() {
        val gaps = Regex("%(\\d\\$)?[a-z]").findAll(File("src/main/res/values/strings.xml").readText()).map { it.value.last() }
        assertEquals(setOf('s'), gaps.toSet())
    }

    @Test
    fun aQuestionOfTheHelperWaitsForItsAnswer() {
        fun line(who: Who, text: String) = Event.HelperLine(false, who, text)
        val question = line(Who.Helper, "Shall I send it?\n")
        assertTrue(asks(listOf(line(Who.Person, "Write to Ann"), question)))
        assertTrue("what it cost comes after that", asks(listOf(question, line(Who.Step, "About 3 cents"))))
        assertFalse(asks(listOf(question, line(Who.Person, "Yes"))))
        assertFalse(asks(listOf(question, line(Who.Helper, "It is sent."))))
        assertFalse(asks(emptyList()))
    }

    @Test
    fun sizesHaveFewDigits() {
        val sizes = listOf(0, 1, 999, 1000, 9_940, 9_960, 999_400, 999_600, 1_449_999, 12_345_678, 5_000_000_000, 4_200_000_000_000_000)
        val words = listOf("0 bytes", "1 byte", "999 bytes", "1 KB", "9.9 KB", "10 KB", "999 KB", "1 MB", "1.4 MB", "12 MB", "5 GB", "4200 TB")
        assertEquals("the same as in words.test.ts of the PC", words, sizes.map(::amount))
        assertNull("there is nothing to save", words(Event.Offer(1, emptyList(), folders = true, more = false)))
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
