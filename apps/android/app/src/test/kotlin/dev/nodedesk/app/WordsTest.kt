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
    private fun table(title: String) = File("../../../docs/one-app.md").readText()
        .substringAfter(title).substringAfter("| --- | --- |\n").lineSequence()
        .takeWhile { it.startsWith("|") }.map { it.trim('|', ' ').replace("`", "").split(" | ") }
    private val contract = table("## What people see")
        .filterNot { (at) -> at.endsWith(", PC") || ", message of Windows" in at }
        .associate { (at, says) -> at.removeSuffix(", phone") to says.substringAfter(" Phone: ") }

    private val texts = DocumentBuilderFactory.newInstance().newDocumentBuilder()
        .parse(File("src/main/res/values/strings.xml")).getElementsByTagName("string")
        .let { all -> (0 until all.length).map { all.item(it) as Element }.associate { it.getAttribute("name") to it.textContent } }
    private val names = R.string::class.java.fields.associate { it.getInt(null) to it.name }

    private fun says(id: Int, name: String = "{pc}") = texts.getValue(names.getValue(id)).replace("%s", name)
    private fun says(words: Words): String = String.format(texts.getValue(names.getValue(words.id)), *Array(words.about.size) { n -> words.about[n].let { if (it is Words) says(it) else it } })
    private fun says(all: List<Words>) = all.joinToString(" ") { says(it) }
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
            remote.waking = true
            put("waking", says(sentence(remote.apply { link = LinkState.Connecting })))
            put("ended: unreachable, after waking", says(sentence(remote.apply { link = LinkState.Ended; why = Why.Unreachable })))
            remote.waking = false
            remote.link = LinkState.Connected
            for (state in listOf(ScreenState.Locked, ScreenState.Off)) put("screen: ${state.wire}", says(sentence(remote.apply { screen = state })))
            put("share: off", says(R.string.notice_apart))
            put("fit: the switch", "${says(R.string.fit)}. ${says(R.string.fit_text)}.")
            put("fit: another device has it", says(R.string.notice_fit_taken))
            put("fit: not possible", says(R.string.notice_not_fit))
            put("the shared clipboard, in the settings", "${says(R.string.set_clipboard)}. ${says(R.string.set_clipboard_text)}.")
            put("paste: nothing is copied", says(R.string.notice_nothing))
            put("paste: turned off on the phone", says(R.string.notice_apart_here))
            put("paste: a picture", says(R.string.notice_picture))
            put("paste: a picture, and the person has gone on", says(R.string.notice_picture_there))
            put("paste: a picture that did not arrive", says(R.string.notice_picture_failed))
            put("paste: a picture for an older PC", says(R.string.notice_picture_old))
            put("microphone: before Android asks", "${says(R.string.microphone_ask)} With the buttons ${says(R.string.microphone_yes)} and ${says(R.string.microphone_no)}")
            put("microphone: on", "${says(R.string.microphone_on)}. ${says(R.string.microphone_on_text)} With the button ${says(R.string.microphone_turn_off)}")
            put("microphone: off", says(R.string.notice_microphone_off))
            put("microphone: failed", says(R.string.notice_microphone_failed))
            put("microphone: not allowed", says(R.string.notice_microphone_refused))
            put("microphone: missing on the PC", says(R.string.notice_microphone_missing))
            put("microphone: the PC can get one", says(R.string.notice_hear))
            put("speak: before it listens", says(R.string.talk_wait))
            put("speak: nothing said yet", says(R.string.talk_hint))
            put("speak: forgotten", says(R.string.notice_talk_forgotten))
            put("speak: no internet", says(R.string.notice_talk_network))
            put("speak: failed", says(R.string.notice_talk_failed))
            put("speak: not allowed", says(R.string.notice_talk_refused))
            put("speak: missing on the phone", says(R.string.notice_no_speech))
            for (voice in Voice.entries) if (voice != Voice.Starting) put("sound check: ${voice.wire}", says(voice.says))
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

    @Test
    fun everySentenceAboutTheWayIsTheOneOfTheContract() {
        val ways = table("the ones about the way with 2.9.0").associate { (at, says) -> at to says }.filterKeys { it.startsWith("way: ") }
        assertEquals(ways, Road.entries.associate { "way: ${it.wire}" to says(it.text).replace("%1\$s", "{pc}") })
    }

    @Test
    fun everySentenceAboutNewVersionsIsTheOneOfTheContract() {
        val offer = Newer("{version}", 23_000_000)
        fun String.gaps() = replace("23 MB", "{size}").replace("5 MB", "{bytes}")
        fun card(tale: Tale) = "${says(tale.title)}. ${says(tale.text)}${tale.steps.joinToString("") { " [${says(it.text)}]" }}".gaps()
        fun card(state: Update, costs: Boolean = false) = card(words(state, offer, 5_000_000, costs)!!)
        fun line(state: Update = Update.Unknown, offer: Newer? = null, looking: Boolean = false, fault: Fault? = null, looks: Boolean = true) =
            says(words(state, offer, looking, fault, looks))
        fun older(state: Update, offer: Newer? = null, looking: Boolean = false, fault: Fault? = null) = says(dev.nodedesk.app.older(offer, state, looking, fault))
        val app = buildMap {
            put("news: there", card(Update.There()))
            put("news: there, the network costs", card(Update.There(), costs = true))
            put("news: there, not allowed yet", card(Update.There(refused = true), costs = true))
            put("news: before Android asks", "${says(R.string.news_allow_title)}. ${says(R.string.news_allow_text)} [${says(R.string.news_allow)}] [${says(R.string.microphone_no)}]")
            put("news: loading", card(Update.Loading(5_000_000)))
            put("news: checking", card(Update.Loading(5_000_000, checking = true)))
            for (until in listOf(Until.Pc, Until.Net)) put("news: waits, ${until.wire}", card(Update.Waits(until)))
            put("news: ready", card(Update.Ready))
            put("news: installing", card(Update.Installing()))
            put("news: installing, no answer", card(Update.Installing(again = true)))
            for (fault in Fault.entries) put("news: ${fault.wire}", card(Update.Failed(fault)).replace(amount(needs(offer)), "{size}"))
            put("news: failed three times", card(Update.Failed(Fault.Android, last = true)))
            put("news: settings", says(R.string.news))
            put("news: settings, there", line(Update.Unknown, offer, looking = true, fault = Fault.Failed))
            put("news: settings, looking", line(Update.Newest, looking = true, fault = Fault.Failed))
            put("news: settings, newest", line(Update.Newest))
            put("news: settings, newer Android", line(Update.TooNew("3")))
            put("news: settings, not looked", line())
            put("news: settings, turned off", line(looks = false))
            put("news: settings, noInternet", line(Update.Newest, fault = Fault.NoInternet))
            put("news: settings, failed", line(Update.Newest, fault = Fault.Wrong))
            put("news: settings, a PC is open", says(R.string.news_busy))
            put("news: settings, switch", "${says(R.string.news_looks)}. ${says(R.string.news_looks_text)}")
            put("news: settings, button", says(R.string.news_look))
            put("news: the dot, for a screen reader", says(R.string.news_dot))
            put("ended: oldVersion, there is a newer one for this phone", "${older(Update.There(), offer)} [${says(R.string.news_update)}]")
            put("ended: oldVersion, this phone has the newest one", older(Update.Newest))
        }
        val contract = table("### New versions of the phone app").associate { (at, says) -> at to says }
        assertEquals(contract.toSortedMap().entries.joinToString("\n"), app.toSortedMap().entries.joinToString("\n"))
        // As long as nobody knows which of the two is older, it says so.
        val unsure = says(words(Why.OldVersion))
        assertEquals(listOf(unsure, unsure, unsure), listOf(older(Update.Unknown), older(Update.Newest, looking = true), older(Update.Newest, fault = Fault.NoInternet)))
        assertEquals(unsure, older(Update.TooNew("3")))
    }

    @Test
    fun aCardOnlySaysWhatIsThere() {
        for (state in listOf(Update.Unknown, Update.Newest, Update.TooNew("3"), Update.There(), Update.Ready)) assertNull("$state", words(state, null, 0, false))
        for (state in listOf(Update.Unknown, Update.Newest)) assertNull("$state", words(state, Newer("3", 5), 0, false))
        assertEquals("a file that grew is not more than whole", 1f, words(Update.Loading(9), Newer("3", 5), 9, false)!!.part)
        assertTrue("a screen reader does not say every number", words(Update.Loading(1), Newer("3", 5), 1, false)!!.restless)
        // Whatever is taken off the card in the settings, the first button is never one that ends something.
        for (fault in Fault.entries) assertTrue("$fault", Step.Cancel !in words(Update.Failed(fault), Newer("3", 5), 0, false)!!.steps)
    }

    /** Those of the table about files that only a PC says: it sends to phones, has folders and is dropped on. The page for shared files has no table. */
    private fun onlyOnAPc(at: String) = listOf("choose", "held", "dropped", "on the card", "list, empty", "nothing to open", "some missing", "quit", "update by hand")
        .any { at.startsWith("post: $it") } || at.startsWith("sides: ") || at.startsWith("marked: ") || ", message of Windows" in at || ", for a phone" in at

    @Test
    fun everySentenceAboutFilesIsTheOneOfTheContract() {
        val pc = Goal("a", "{pc}")
        val from = Goal("a", "{device}")
        fun job(step: Phase, why: Holds? = null, files: Int = 1, left: Long? = null, direct: Boolean? = true, name: String? = "{what}", out: Boolean = true) =
            Giving("j", if (out) pc else from, step, why, name.takeIf { files == 1 }, files, 7, 1, 2, left, direct, out)
        fun past(end: End, why: Reason? = null, name: String? = "{what}", files: Int = 1, failed: Int = 0, links: Int = 0, same: Int = 0, out: Boolean = true) =
            Given("p", if (out) pc else from, 0, end, why, name, files, 0, failed, Missing("{name}", Reason.Gone).takeIf { failed > 0 }, links, false, same, out)
        /** The numbers that stand for gaps. */
        fun String.gaps() = replace("77", "{files}").replace("7", "{nth}").replace("9", "{count}")
        fun reason(why: Reason) = says(words(why, "{name}", "{pc}"))
        /** The same for files that go away and for files that come. */
        fun both(say: (Boolean) -> String) = say(true) + " or " + say(false)
        val office = Device("a", "{pc}", true, null, null)
        fun grey(mark: Mark, older: Boolean = false) = says(grey(office, Status(mark, 0), older)!!)
        val app = buildMap {
            put("post: grey, no", grey(Mark.Offline))
            put("post: grey, off", grey(Mark.Off))
            put("post: grey, older", grey(Mark.Online, older = true))
            put("post: busy", says(R.string.post_busy))
            put("post: looking", says(words(job(Phase.Looking)).text))
            put("post: checking", says(words(job(Phase.Checking)).text))
            put("post: waiting, another one is before it", says(words(job(Phase.Waiting)).title))
            for (why in Holds.entries - Holds.Paused) put("post: waiting, ${why.wire}", says(words(job(Phase.Waiting, why)).text))
            put("post: paused", says(words(job(Phase.Waiting, Holds.Paused)).title))
            put("post: reading", both { says(words(job(Phase.Reading, out = it)).text) })
            fun again(same: Int) = says(ended(past(End.Done, files = 77, same = same), "").text.drop(1)).gaps()
            put("post: read again", again(77) + " If somebody moved some of them already: " + again(9))
            put("post: list, checked", says(told(past(End.Done, same = 1), "")).substringAfterLast(" · "))
            put("post: moving", both { says(words(job(Phase.Moving, left = 5, out = it)).title).replace("less than a minute left", "{time}") })
            put("post: moving, several", both { says(words(job(Phase.Moving, files = 9, left = 5, out = it)).title).replace("less than a minute left", "{time}").gaps() })
            put("post: time", listOf(59L, 60L, 9 * 60L, 3600L, 9 * 3600L, 24 * 3600L).joinToString { says(time(it)).replace("9", "{n}") })
            put("post: how much", says(words(job(Phase.Moving)).text).replace("1 byte", "{bytes}").replace("2 bytes", "{size}"))
            put("post: more than three", says(R.string.post_more, "{count}"))
            put("post: no direct way", says(words(job(Phase.Moving, direct = false)).text))
            put("post: moving, phone", says(R.string.post_leave) + " If Android does not allow that: " + says(R.string.post_keep))
            put("post: share, phone: another app shares a file", says(R.string.share_to) + ", and then the PCs")
            put("post: share, only text, phone", says(R.string.share_text))
            put("post: share, nothing to open, phone", says(R.string.share_none))
            put("post: received, just now", says(ended(past(End.Done, name = null, files = 9, out = false), "").text) + " For one: " + says(ended(past(End.Done, out = false), "").text))
            put("post: list, received", says(told(past(End.Done, out = false), "{time}")).removeSuffix(" · 0 bytes"))
            put("post: sent, just now", says(ended(past(End.Done, name = null, files = 9), "").text) + " For one: " + says(ended(past(End.Done), "").text))
            put("post: list", both { says(whole("{what}", 1, if (it) pc else from, it)) })
            put("post: list, sent", says(told(past(End.Done), "{time}")).removeSuffix(" · 0 bytes"))
            put("post: list, some failed", both { says(told(past(End.Done, files = 77, failed = 9, out = it), "").take(1)).gaps() } + " Then the sentence of the first one")
            put("post: list, cancelled", says(told(past(End.Cancelled), "{time}")))
            put("post: list, cancelled there", says(told(past(End.Cancelled, Reason.Cancelled), "{time}")))
            put("post: links", listOf(9, 1).map { says(told(past(End.Done, links = it), "").drop(1)) }.joinToString(" For one: ").replace("9", "{count}"))
            put("post: did not get there", says(ended(past(End.Failed), "").title))
            for (why in Reason.entries - Reason.Cancelled) put("post: ${why.wire}" + if (why == Reason.Closed) ", phone" else "", if (why == Reason.Full || why == Reason.Failed) both { says(words(why, "{name}", "{pc}", it)) } else reason(why))
        }
        // "this PC" is "this phone" here.
        val told = table("### Files through the second door").filterNot { (at) -> onlyOnAPc(at) }.associate { (at, says) ->
            at to says.replace("This PC", "This phone").replace("this PC", "this phone")
        }
        assertEquals(told.toSortedMap().entries.joinToString("\n"), app.toSortedMap().entries.joinToString("\n"))
        assertEquals("the reason for the first one comes after it", listOf(R.string.post_part, R.string.files_gone), told(past(End.Done, files = 77, failed = 9), "").map { it.id })
        assertEquals(says(R.string.post_there), says(ended(past(End.Done), "").text))
    }

    @Test
    fun aLineAboutFilesSaysWhatIsKnown() {
        val to = Goal("a", "Office")
        val job = Giving("j", to, Phase.Moving, null, null, 0, 0, 0, 0, null, null)
        assertEquals("Files to Office", says(words(job).title))
        assertEquals("nobody knows how large they are yet", emptyList<Words>(), words(job).text)
        assertEquals("1 file to Office", says(words(job.copy(files = 1)).title))
        assertEquals("12 files to Office", says(words(job.copy(files = 12)).title))
        val next = job.copy(id = "k", step = Phase.Waiting, name = "100%s.txt", files = 1, size = 5)
        assertEquals("a name is never read as a gap", listOf("Next: 100%s.txt to Office"), words(job.copy(size = 5), next).text.map { says(it) })
        val past = Given("p", to, 0, End.Failed, null, null, 3, 5, 3, null, 0, false)
        assertEquals("3 files could not be sent.", says(ended(past, "").text))
        assertEquals("In Downloads on Office, just now · 5 bytes. A link to another folder was left out.", says(told(past.copy(end = End.Done, failed = 0, links = 1), "just now")))
        val huge = job.copy(files = 12, bytes = 2, size = 5, left = 130)
        assertEquals("12 files to Office, 2 minutes left", says(words(huge.copy(step = Phase.Reading)).title))
        assertEquals("2 bytes of 5 bytes", says(words(huge.copy(step = Phase.Waiting, why = Holds.Paused)).text))
        val same = past.copy(end = End.Done, failed = 0, same = 3)
        assertEquals("In Downloads on Office, just now · 5 bytes · checked", says(told(same, "just now")))
        assertEquals("only if nothing is missing in it", "In Downloads on Office, just now · 5 bytes", says(told(same.copy(same = 2), "just now")))
        assertEquals("In Downloads on Office, just now · 5 bytes · checked. A link to another folder was left out.", says(told(same.copy(links = 1), "just now")))
        assertNull("nobody knows whether it is there, so it can wait there", grey(Device("a", "Office", true, null, null), null, older = false))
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
