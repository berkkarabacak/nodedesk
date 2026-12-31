package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

private const val SECOND = 1000L
private const val MINUTE = 60 * SECOND
private const val DAY = 24 * 60 * MINUTE
private const val OLD = "2.0.0-preview.13"
private const val NEW = "2.0.0-preview.14"
private const val SIZE = 20_000_000L

/** Its time only passes when a test says so. */
class FakeClock : Clock {
    override var now = 5 * MINUTE
    override var today = 20_000 * DAY
    private val plans = mutableListOf<Pair<Long, () -> Unit>>()
    override fun later(time: Long, what: () -> Unit): () -> Unit {
        val plan = now + time to what
        plans += plan
        return { plans -= plan }
    }

    fun pass(time: Long) {
        val end = now + time
        while (true) {
            val next = plans.filter { it.first <= end }.minByOrNull { it.first } ?: break
            plans -= next
            today += next.first - now
            now = next.first
            next.second()
        }
        today += end - now
        now = end
    }
}

class FakeInstalls(version: String = OLD) : Installs {
    override val copy: Copy? = Copy(version, 36, "/updates")
    var may = true
    var space = Long.MAX_VALUE

    /** What was asked about the space and has no answer yet. */
    var slow: MutableList<() -> Unit>? = null
    val done = mutableListOf<String>()
    override fun allowed() = may
    override fun room(bytes: Long, answer: (Boolean) -> Unit) {
        val say = { answer(space >= bytes) }
        slow?.add(say) ?: say()
    }
    override fun begin(file: String, version: String) { done += "$version from $file" }
    override fun clean() { done += "clean" }
}

class UpdatesTest {
    private val engine = object : Engine by FakeEngine("{}") {
        val calls = mutableListOf<String>()
        override fun news(mine: String, sdk: Int, address: String?, key: String?) { calls += "look" }
        override fun fetchNews(folder: String) { calls += "load" }
        override fun stopNews(forget: Boolean) { calls += if (forget) "forget" else "stop" }
    }
    private val saved = FakePreferences().apply { map["news.was"] = OLD }
    private val choices = Choices(saved)
    private val clock = FakeClock()
    private val installs = FakeInstalls()
    private val updates = Updates(engine, choices, installs, clock)

    private fun calls() = engine.calls.toList().also { engine.calls.clear() }
    private fun hear(state: Tidings, version: String = NEW, bytes: Long = 0) = updates.on(Event.News(state, version, SIZE, bytes, "/updates/new.apk"))
    private fun fail(fault: Fault, loading: Boolean = true) = updates.on(Event.News(Tidings.Failed, fault = fault, loading = loading))
    private fun open() {
        updates.seen(true)
        updates.front(true)
    }

    private fun close() {
        updates.front(false)
        updates.seen(false)
    }

    /** Somebody has opened the app, and there is a new version. */
    private fun offered() {
        open()
        clock.pass(SECOND)
        hear(Tidings.There)
        assertEquals(listOf("look"), calls())
        assertEquals(Update.There(), updates.state)
    }

    private fun loading() {
        offered()
        updates.update()
        assertEquals(listOf("load"), calls())
        hear(Tidings.Moving, bytes = 500)
        assertEquals(Update.Loading(500), updates.state)
    }

    private fun installing() {
        loading()
        hear(Tidings.Checking)
        assertEquals(Update.Loading(500, checking = true), updates.state)
        hear(Tidings.Ready)
        assertEquals(Update.Installing(), updates.state)
        assertEquals(listOf("$NEW from /updates/new.apk"), installs.done)
    }

    @Test
    fun aCopyOfSomebodyElseNeverLooks() {
        val other = Updates(engine, choices, NoInstalls, clock)
        other.seen(true)
        other.look()
        other.sooner()
        other.update()
        clock.pass(DAY)
        assertEquals(emptyList<String>(), calls())
        assertFalse(other.card || other.dot || other.looking)
    }

    @Test
    fun itLooksWhenSomebodyOpensTheAppButNotAgainAndAgain() {
        clock.pass(DAY)
        assertEquals("nobody is there", emptyList<String>(), calls())
        open()
        assertEquals("the list comes first", emptyList<String>(), calls())
        clock.pass(SECOND)
        assertEquals(listOf("look"), calls())
        hear(Tidings.None)
        assertEquals(Update.Newest, updates.state)
        repeat(5) {
            close()
            clock.pass(10 * MINUTE)
            open()
            clock.pass(SECOND)
        }
        assertEquals(emptyList<String>(), calls())
        close()
        clock.pass(10 * MINUTE)
        open()
        close()
        clock.pass(MINUTE)
        assertEquals("gone again before it began", emptyList<String>(), calls())
        open()
        clock.pass(SECOND)
        assertEquals(listOf("look"), calls())
    }

    @Test
    fun aLookThatFailedIsRepeatedAtTheNextOpening() {
        open()
        clock.pass(SECOND)
        fail(Fault.NoInternet, loading = false)
        assertEquals(Update.Unknown to Fault.NoInternet, updates.state to updates.fault)
        close()
        open()
        clock.pass(14 * MINUTE)
        assertEquals("not at once", listOf("look"), calls())
        close()
        clock.pass(MINUTE)
        open()
        clock.pass(SECOND)
        assertEquals(listOf("look"), calls())
        hear(Tidings.There)
        assertNull(updates.fault)
    }

    @Test
    fun nothingBeginsWhileAPcIsOnTheScreen() {
        open()
        updates.busy(true)
        clock.pass(DAY)
        updates.look()
        assertEquals(emptyList<String>(), calls())
        updates.busy(false)
        clock.pass(SECOND)
        assertEquals(listOf("look"), calls())
        // A look that has begun is not worth ending.
        updates.busy(true)
        hear(Tidings.There)
        assertEquals(Update.There(), updates.state)
        updates.update()
        assertEquals(Update.There(), updates.state)
        assertEquals(emptyList<String>(), calls())
    }

    @Test
    fun withoutInternetItWaitsWithTheFirstLook() {
        updates.network(false)
        open()
        clock.pass(DAY)
        assertEquals(emptyList<String>(), calls())
        updates.network(true)
        clock.pass(SECOND)
        assertEquals(listOf("look"), calls())
    }

    @Test
    fun whoeverTurnsItOffIsLeftAlone() {
        updates.looks(false)
        open()
        clock.pass(DAY)
        updates.sooner()
        assertEquals(emptyList<String>(), calls())
        updates.look()
        assertEquals("only when the person wants it", listOf("look"), calls())
        hear(Tidings.There)
        assertFalse(updates.card || updates.dot)
        updates.update()
        assertTrue("the person has begun it", updates.card && updates.dot)
        updates.cancel()
        updates.looks(true)
        assertTrue(updates.card && updates.dot)
    }

    @Test
    fun anOldVersionIsAReasonToLookAtOnce() {
        open()
        clock.pass(SECOND)
        hear(Tidings.None)
        updates.busy(true)
        updates.busy(false)
        updates.sooner()
        assertEquals(listOf("look", "look"), calls())
    }

    @Test
    fun laterMeansThreeDays() {
        offered()
        assertTrue(updates.card)
        updates.later()
        assertFalse(updates.card)
        assertTrue("the settings still say it", updates.dot)
        clock.pass(3 * DAY - 1)
        assertFalse(updates.card)
        clock.pass(1)
        assertTrue(updates.card)
        updates.later()
        updates.look()
        hear(Tidings.There, "2.0.0-preview.15")
        assertTrue("an even newer one is news", updates.card)
        updates.later()
        assertFalse(updates.card)
        updates.update()
        assertTrue("whoever begins it in the settings sees it in the list too", updates.card)
        updates.toldWhy(false)
        updates.later()
        clock.today -= 400 * DAY
        assertTrue("a wrong clock does not hide it for a year", updates.card)
    }

    @Test
    fun aVersionForANewerAndroidIsNoOffer() {
        open()
        clock.pass(SECOND)
        hear(Tidings.TooNew)
        assertEquals(Update.TooNew(NEW), updates.state)
        assertFalse(updates.card || updates.dot)
        updates.update()
        assertEquals(listOf("look"), calls())
    }

    @Test
    fun thePermissionComesBeforeTheLoading() {
        installs.may = false
        offered()
        updates.update()
        assertEquals(Update.Asks, updates.state)
        assertTrue(updates.explains)
        assertNull(updates.page)
        updates.toldWhy(false)
        assertEquals(Update.There(), updates.state)
        assertFalse(updates.explains)
        updates.update()
        updates.toldWhy(true)
        assertEquals(AndroidPage.Permission, updates.page)
        updates.opened(AndroidPage.Permission, true)
        assertNull(updates.page)
        assertFalse("not below the page of Android", updates.explains)
        updates.update()
        assertTrue("Android has lost the way back, so it is said once more", updates.explains)
        updates.toldWhy(true)
        updates.opened(AndroidPage.Permission, true)
        close()
        clock.pass(5 * MINUTE)
        open()
        updates.permitted()
        assertEquals("the person said no there", Update.There(refused = true), updates.state)
        updates.update()
        updates.toldWhy(true)
        updates.opened(AndroidPage.Permission, false)
        assertEquals("the phone has no such page", Update.There(refused = true), updates.state)
        updates.update()
        updates.toldWhy(true)
        close()
        clock.pass(5 * MINUTE)
        installs.may = true
        open()
        updates.permitted()
        assertEquals(listOf("load"), calls())
        hear(Tidings.Ready)
        assertEquals("the person was there for this", Update.Installing(), updates.state)
    }

    @Test
    fun aLookDoesNotDisturbWhatThePersonHasBegun() {
        installs.may = false
        offered()
        clock.pass(61 * MINUTE)
        updates.look()
        updates.update()
        hear(Tidings.There)
        assertEquals(Update.Asks, updates.state)
        installs.may = true
        installs.slow = mutableListOf()
        updates.permitted()
        updates.busy(true)
        installs.slow!!.forEach { it() }
        assertEquals("too late", listOf("look", "stop"), calls())
        assertEquals(Update.Waits(Until.Pc), updates.state)
    }

    @Test
    fun aLoadingTakesThePlaceOfALook() {
        offered()
        updates.look()
        updates.update()
        assertEquals(listOf("look", "load"), calls())
        assertFalse("its answer never comes", updates.looking)
    }

    @Test
    fun withoutRoomNothingIsLoaded() {
        installs.space = 3 * SIZE + (50 shl 20) - 1
        offered()
        updates.update()
        assertEquals(Update.Failed(Fault.NoRoom), updates.state)
        assertEquals(emptyList<String>(), calls())
        installs.space++
        updates.update()
        assertEquals(listOf("load"), calls())
        hear(Tidings.Moving, bytes = 1000)
        updates.busy(true)
        installs.space -= 1000
        updates.busy(false)
        assertEquals("what is loaded needs no more room", listOf("stop", "load"), calls())
    }

    @Test
    fun aNetworkThatBeginsToCostEndsTheLoading() {
        loading()
        updates.costs(true)
        assertEquals(Update.There(), updates.state)
        assertEquals("the part stays", listOf("stop"), calls())
        updates.update()
        assertEquals("the card has said what it costs", listOf("load"), calls())
        updates.costs(true)
        hear(Tidings.Moving, bytes = 600)
        assertEquals(Update.Loading(600), updates.state)
        updates.costs(false)
        assertEquals(emptyList<String>(), calls())
    }

    @Test
    fun itGoesOnWhenTheNetworkCostsNothingAnyMore() {
        loading()
        updates.costs(true)
        updates.costs(false)
        assertEquals("the person has said yes to it before", Update.Loading(500), updates.state)
        assertEquals(listOf("stop", "load"), calls())
        // A moment without any network, with one that costs, and then the old one again.
        fail(Fault.NoInternet)
        updates.network(true)
        updates.costs(true)
        updates.costs(false)
        assertEquals(listOf("load", "stop", "load"), calls())
        // Out of the house, and back only in the evening.
        close()
        updates.costs(true)
        open()
        assertEquals(Update.There(), updates.state)
        close()
        updates.costs(false)
        assertEquals("not while nobody sees the app", Update.Waits(Until.Back), updates.state)
        calls()
        open()
        assertEquals(listOf("load"), calls())
    }

    @Test
    fun itDoesNotGoOnWhenThePersonDoesNotWantItAnyMore() {
        loading()
        updates.costs(true)
        updates.later()
        updates.costs(false)
        assertEquals(Update.There(), updates.state)
        assertEquals(listOf("stop"), calls())
        updates.costs(true)
        updates.costs(false)
        assertEquals("nobody has touched it", emptyList<String>(), calls())
    }

    @Test
    fun whoeverComesBackWithACostlyNetworkIsAskedAgain() {
        loading()
        close()
        updates.costs(true)
        assertEquals(Update.Waits(Until.Back), updates.state)
        open()
        assertEquals(Update.There(), updates.state)
        assertEquals(listOf("stop"), calls())
    }

    @Test
    fun aBreakIsTriedAgainAfterLongerAndLongerTimes() {
        loading()
        for (pause in listOf(2, 5, 15, 30, 30)) {
            fail(Fault.NoInternet)
            clock.pass(pause * SECOND - 1)
            assertEquals(emptyList<String>(), calls())
            clock.pass(1)
            assertEquals(listOf("load"), calls())
            assertEquals("the sentence does not flicker", Update.Waits(Until.Net), updates.state)
        }
        hear(Tidings.Moving, bytes = 900)
        assertEquals(Update.Loading(900), updates.state)
        fail(Fault.NoInternet)
        updates.network(true)
        assertEquals("at once with a new network", listOf("load"), calls())
        clock.pass(MINUTE)
        assertEquals("and only once", emptyList<String>(), calls())
        fail(Fault.NoInternet)
        updates.costs(true)
        assertEquals(Update.There(), updates.state)
        clock.pass(MINUTE)
        assertEquals(listOf("stop"), calls())
    }

    @Test
    fun loadingStopsForAPcAndWhileNobodyIsThere() {
        loading()
        updates.busy(true)
        assertEquals(Update.Waits(Until.Pc), updates.state)
        close()
        open()
        assertEquals("the PC is still there", Update.Waits(Until.Pc), updates.state)
        assertEquals(setOf("stop"), calls().toSet())
        updates.busy(false)
        assertEquals(listOf("load"), calls())
        close()
        assertEquals(Update.Waits(Until.Back), updates.state)
        clock.pass(10 * SECOND)
        open()
        assertEquals(Update.Loading(500), updates.state)
        assertEquals(listOf("stop", "load"), calls())
    }

    @Test
    fun onlyWhoeverHasStayedIsNotAskedAgain() {
        loading()
        close()
        clock.pass(MINUTE - 1)
        open()
        hear(Tidings.Ready)
        assertEquals(Update.Installing(), updates.state)
        updates.reply(Reply.No)
        updates.update()
        close()
        clock.pass(MINUTE)
        open()
        hear(Tidings.Ready)
        assertEquals("the app must not close by itself now", Update.Ready, updates.state)
        updates.update()
        updates.busy(true)
        updates.busy(false)
        hear(Tidings.Ready)
        assertEquals(Update.Ready, updates.state)
        calls()
        updates.update()
        assertEquals("everything is checked once more", listOf("load"), calls())
        hear(Tidings.Ready)
        assertEquals(Update.Installing(), updates.state)
        assertEquals(2, installs.done.size)
    }

    @Test
    fun cancelDeletesWhatWasLoaded() {
        loading()
        updates.cancel()
        assertEquals(Update.There(), updates.state)
        assertEquals(listOf("forget"), calls())
        hear(Tidings.Moving, bytes = 700)
        hear(Tidings.Ready)
        assertEquals("a late word of it", Update.There(), updates.state)
        updates.update()
        assertEquals(Update.Loading(0), updates.state)
    }

    @Test
    fun aVersionThatWasTakenBackIsNotInstalled() {
        loading()
        fail(Fault.Gone)
        assertEquals(Update.Failed(Fault.Gone), updates.state)
        assertNull(updates.offer)
        assertTrue(updates.card)
        updates.later()
        assertEquals(Update.Unknown, updates.state)
        assertFalse(updates.card)
    }

    @Test
    fun whatIsLoadedCanWait() {
        loading()
        updates.busy(true)
        updates.busy(false)
        hear(Tidings.Ready)
        assertEquals(Update.Ready, updates.state)
        assertTrue(updates.card)
        updates.later()
        assertFalse(updates.card)
        assertEquals("the settings still have it", Update.Ready, updates.state)
        assertTrue(updates.dot)
    }

    /** The list can be without a size, but whoever pays for the network has to read one. */
    @Test
    fun aSizeIsAlwaysSaid() {
        open()
        clock.pass(SECOND)
        updates.on(Event.News(Tidings.There, NEW))
        assertTrue(updates.offer!!.size > 20_000_000)
    }

    @Test
    fun anEvenNewerVersionIsLoadedInItsPlace() {
        loading()
        hear(Tidings.There, "2.0.0-preview.15")
        assertEquals("2.0.0-preview.15", updates.offer?.version)
        hear(Tidings.Ready, "2.0.0-preview.15")
        assertEquals("2.0.0-preview.15 from /updates/new.apk", installs.done.last())
    }

    @Test
    fun theQuestionOfAndroidOpensOnlyWhereSomebodySeesIt() {
        installing()
        close()
        updates.reply(Reply.Asks)
        assertNull(updates.page)
        open()
        assertEquals(AndroidPage.Question, updates.page)
        updates.opened(AndroidPage.Question, true)
        updates.front(false)
        clock.pass(MINUTE)
        updates.front(true)
        clock.pass(10 * SECOND - 1)
        assertEquals("the phone may be looking through the file", Update.Installing(), updates.state)
        clock.pass(1)
        assertEquals(Update.Installing(again = true), updates.state)
        updates.update()
        assertEquals("the same page once more", AndroidPage.Question, updates.page)
        assertEquals(1, installs.done.size)
        updates.opened(AndroidPage.Question, true)
        updates.reply(Reply.No)
        assertEquals("no is an answer", Update.Ready, updates.state)
        clock.pass(DAY)
        assertEquals(Update.Ready, updates.state)
    }

    @Test
    fun theQuestionNeverCoversAPc() {
        installing()
        updates.busy(true)
        updates.reply(Reply.Asks)
        assertNull(updates.page)
        updates.busy(false)
        assertEquals(AndroidPage.Question, updates.page)
        updates.opened(AndroidPage.Question, false)
        assertEquals(Update.Failed(Fault.Android), updates.state)
    }

    @Test
    fun silenceEndsAfterThreeMinutes() {
        installing()
        updates.update()
        assertEquals("a second touch changes nothing", Update.Installing(), updates.state)
        clock.pass(3 * MINUTE - 1)
        assertEquals(Update.Installing(), updates.state)
        clock.pass(1)
        assertEquals(Update.Failed(Fault.Android), updates.state)
        updates.reply(Reply.Asks)
        assertEquals("better late than never", AndroidPage.Question, updates.page)
        assertEquals(Update.Installing(), updates.state)
    }

    @Test
    fun afterThreeFailuresOnlyTheWebsiteIsLeft() {
        offered()
        for (nth in 1..3) {
            updates.update()
            if (nth == 2) fail(Fault.Wrong) else {
                hear(Tidings.Ready)
                updates.reply(Reply.Failed(Fault.Android))
            }
            assertEquals(nth == 3, (updates.state as Update.Failed).last)
        }
        calls()
        updates.update()
        assertEquals(emptyList<String>(), calls())
        updates.look()
        hear(Tidings.There)
        assertTrue((updates.state as Update.Failed).last)
        updates.look()
        hear(Tidings.There, "2.0.0-preview.15")
        assertEquals("a newer one begins at zero", Update.There(), updates.state)
        updates.update()
        fail(Fault.Wrong)
        assertEquals(Update.Failed(Fault.Wrong), updates.state)
    }

    @Test
    fun whatThePhoneRefusesIsNoAccident() {
        offered()
        for (fault in listOf(Fault.Blocked, Fault.OtherCopy, Fault.Unfit, Fault.NoRoom, Fault.Blocked)) {
            updates.update()
            hear(Tidings.Ready)
            updates.reply(Reply.Failed(fault))
            assertEquals(Update.Failed(fault), updates.state)
        }
        updates.later()
        assertEquals(Update.There(), updates.state)
        assertFalse("it does not come back at once", updates.card)
        assertTrue(updates.dot)
    }

    @Test
    fun theFirstStartOfANewVersionTidiesUp() {
        saved.map["news.quiet"] = "$NEW 5"
        val next = FakeInstalls(NEW)
        val now = Updates(engine, Choices(saved), next, clock)
        assertTrue(now.fresh && now.card)
        assertEquals(listOf("clean"), next.done)
        assertEquals(NEW to null, saved.map["news.was"] to saved.map["news.quiet"])
        now.later()
        assertFalse(now.card)
        assertFalse(Updates(engine, Choices(saved), FakeInstalls(NEW), clock).fresh)
        saved.map.clear()
        assertFalse("nobody has updated anything", Updates(engine, Choices(saved), FakeInstalls(NEW), clock).fresh)
    }

    @Test
    fun puttingEverythingBackForgetsNoVersion() {
        offered()
        updates.looks(false)
        updates.later()
        val marks = saved.map.filterKeys { it.startsWith("news.") }
        assertEquals(2, marks.size)
        choices.putBack()
        assertTrue(choices.news)
        assertEquals(marks, saved.map.filterKeys { it.startsWith("news.") })
        assertFalse(updates.card)
    }

    @Test
    fun theModelPassesOnWhatHappens() {
        val fake = FakeEngine("""{"e":"account","state":"in","email":"ann@example.com","problem":null,"name":"Phone",""" +
            """"devices":[{"id":"a","name":"Office","platform":"windows","used":null,"here":"yes"}]}""")
        val model = Model(fake, FakeGoogle(), choices, { Glass(100, 60) }, {}, true, updates) { true }
        model.network(true)
        model.metered(true)
        model.back()
        clock.pass(SECOND)
        assertEquals(listOf("look"), calls())
        assertTrue(updates.costs)
        model.on(event("""{"e":"news","state":"there","version":"$NEW","size":5}""")!!)
        assertEquals(Newer(NEW, 5), updates.offer)
        updates.update()
        model.connect("a")
        assertEquals(Update.Waits(Until.Pc), updates.state)
        assertTrue(updates.busy)
        model.on(Event.Link(LinkState.Connecting, null))
        model.on(Event.Link(LinkState.Reconnecting, null))
        assertTrue(updates.busy)
        calls()
        model.on(Event.Link(LinkState.Ended, Why.OldVersion))
        assertEquals("only the reason is on the screen", listOf("load"), calls())
        model.connect("a")
        model.leave()
        assertFalse(updates.busy)
        model.away()
        assertEquals(Update.Waits(Until.Back), updates.state)
        updates.cancel()
        model.back()
        calls()
        model.refresh()
        assertEquals("pulling the list down looks too", listOf("look"), calls())
        hear(Tidings.There)
        model.connect("a")
        model.on(Event.Link(LinkState.Ended, Why.OldVersion))
        calls()
        model.updateNow()
        assertEquals(Page.Settings, model.page)
        assertTrue(model.toNews)
        assertEquals(listOf("load"), calls())
        updates.cancel()
        choices.news = false
        calls()
        model.refresh()
        assertEquals("not for whoever has turned it off", emptyList<String>(), calls())
        model.putBack()
        assertTrue(choices.news)
    }
}
