package dev.nodedesk.app

import android.content.Context
import android.content.IntentSender
import android.content.SharedPreferences
import android.view.Surface
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class FakeEngine(private val account: String) : Engine {
    val calls = mutableListOf<String>()

    /** What went to one of the open PCs, with its id in front. */
    val to = mutableListOf<String>()
    var front: String? = null
    var settings = "{}"
    override fun settings() = settings
    private fun call(pc: String, what: String) {
        to += "$pc $what"
        call(what)
    }
    override fun start(
        context: Context, folder: String, deviceName: String, machine: String, downloads: String?, tokens: Tokens, shelf: Shelf, board: Board,
        google: String?,
    ) {}
    override fun listen(listener: Listener?) {}
    override fun account() = account
    override fun signIn() = call("signIn")
    override fun signOut() = call("signOut")
    override fun look(yes: Boolean) = call("look $yes")
    override fun refresh() = call("refresh")
    override fun rename(id: String, name: String) = call("rename $id $name")
    override fun remove(id: String) = call("remove $id")
    override fun cancelChange() = call("cancelChange")
    override fun connect(id: String, width: Int, height: Int, fps: Int, sound: Boolean) =
        call("connect $id $width $height $fps $sound")
    override fun front(pc: String?) { front = pc }
    override fun surface(pc: String, surface: Surface?) {}
    override fun send(pc: String, message: String) = call(pc, message)
    override fun sendFiles(pc: String, names: Array<String>, sizes: LongArray, files: IntArray) =
        call(pc, "sendFiles ${names.toList()} ${sizes.toList()} ${files.toList()}")
    override fun saveFiles(pc: String, offer: Int) = call(pc, "saveFiles $offer")
    override fun cancelFiles(pc: String, job: String) = call(pc, "cancelFiles $job")
    override fun giveFiles(to: String, names: Array<String>, sizes: LongArray, files: IntArray) =
        call("giveFiles $to ${names.toList()} ${sizes.toList()} ${files.toList()}")
    override fun cancelGiving(id: String) = call("cancelGiving $id")
    override fun giveAgain(id: String) = call("giveAgain $id")
    override fun pauseGiving(id: String, on: Boolean) = call("pauseGiving $id $on")
    override fun giveAnyway(id: String) = call("giveAnyway $id")
    override fun clearFiles() = call("clearFiles")
    override fun microphone(pc: String, on: Boolean) = call(pc, "microphone $on")
    override fun level(microphone: Boolean) = 0

    /** On its own, because it belongs to every connection. */
    val metered = mutableListOf<Boolean>()
    override fun metered(on: Boolean) { metered += on }
    var shares = false
    override fun share(on: Boolean) { shares = on }
    override fun copied(pc: String, png: ByteArray?) = call(pc, "copied ${png?.size}")
    override fun disconnect(pc: String) = call(pc, "disconnect")
    override fun networkChanged(other: Boolean) {}
    private fun call(what: String) { calls += what }
}

class FakeGoogle : SignIn {
    /** The one who waits for an answer. */
    var waits: ((Answer) -> Unit)? = null
    lateinit var closed: Answer
    override fun ask(answer: (Answer) -> Unit) { waits = answer }
    override fun read(result: ActivityResult) = closed
    override fun token(email: String?, refused: String?) = null
}

class FakePreferences : SharedPreferences, SharedPreferences.Editor {
    val map = mutableMapOf<String, Any?>()
    override fun getAll() = map
    override fun getString(key: String, default: String?) = map[key] as String? ?: default
    override fun getStringSet(key: String, default: Set<String>?) = default
    override fun getInt(key: String, default: Int) = default
    override fun getLong(key: String, default: Long) = default
    override fun getFloat(key: String, default: Float) = map[key] as Float? ?: default
    override fun getBoolean(key: String, default: Boolean) = map[key] as Boolean? ?: default
    override fun contains(key: String) = key in map
    override fun edit() = this
    override fun registerOnSharedPreferenceChangeListener(l: SharedPreferences.OnSharedPreferenceChangeListener?) {}
    override fun unregisterOnSharedPreferenceChangeListener(l: SharedPreferences.OnSharedPreferenceChangeListener?) {}
    override fun putString(key: String, value: String?) = apply { map[key] = value }
    override fun putStringSet(key: String, values: Set<String>?) = this
    override fun putInt(key: String, value: Int) = this
    override fun putLong(key: String, value: Long) = this
    override fun putFloat(key: String, value: Float) = apply { map[key] = value }
    override fun putBoolean(key: String, value: Boolean) = apply { map[key] = value }
    override fun remove(key: String) = apply { map.remove(key) }
    override fun clear() = apply { map.clear() }
    override fun commit() = true
    override fun apply() {}
}

class ModelTest {
    private val office = Device("a", "Office", true, null, Here.No)
    private val signedIn = Event.Account(AccountState.In, "ann@example.com", null, "Phone", listOf(office))
    private val signedOut = Event.Account(AccountState.Out, null, null, "Phone", emptyList())

    private val engine = FakeEngine(
        """{"e":"account","state":"in","email":"ann@example.com","problem":null,"name":"Phone",""" +
            """"devices":[{"id":"a","name":"Office","platform":"windows","used":null,"here":"no"}]}""",
    )
    private val google = FakeGoogle()
    private val saved = FakePreferences()
    private val copied = mutableListOf<String>()
    private val model = Model(engine, google, Choices(saved), { Glass(2712, 120) }, copied::add, true) { true }
    private fun link(state: LinkState, why: Why? = null) = model.on(Event.Link(state, why))
    private fun connected() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
    }

    private fun files(job: Job, state: Going, why: Trouble? = null) = Event.Files(job, state, "a.txt", 1, 1, 0, 5, why)

    @Test
    fun filesOfThePcMoveOnlyWhenThePersonWantsThem() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        val remote = model.remote!!
        model.on(Event.Displays(emptyList(), 1, true))
        model.on(Event.Displays(emptyList(), 1))
        assertEquals(true, remote.files)
        val offer = Event.Offer(-3, listOf(Listed("a.txt", 5)), folders = false, more = false)
        model.on(offer)
        engine.calls.clear()
        assertSame(offer, remote.offer)
        model.saveFiles()
        model.saveFiles()
        assertEquals("two taps are one", listOf("saveFiles -3"), engine.calls)
        model.on(files(Job.Save, Going.Moving))
        model.cancelFiles(Job.Save)
        assertEquals("cancelFiles save", engine.calls.last())
        model.on(files(Job.Save, Going.Failed, Trouble.Cancelled))
        assertEquals(emptyMap<Job, Event.Files>(), remote.jobs)
        assertEquals("it can be saved again", false, remote.taken)
        model.saveFiles()
        model.on(files(Job.Save, Going.Failed, Trouble.Full))
        assertSame(offer, remote.offer)
        assertEquals(Trouble.Full, remote.jobs[Job.Save]?.why)
        model.saveFiles()
        model.on(files(Job.Send, Going.Done))
        assertSame("the other direction changes nothing", offer, remote.offer)
        model.on(files(Job.Save, Going.Done))
        assertNull(remote.offer)
        model.on(offer)
        model.on(offer.copy(files = emptyList()))
        assertNull("something else was copied", remote.offer)
        model.on(offer)
        link(LinkState.Reconnecting)
        assertNull(remote.offer)
        assertEquals("what was said stays", Going.Done, remote.jobs[Job.Save]?.state)
    }

    @Test
    fun filesOfThePhoneGoToTheEngine() {
        model.connect("a")
        engine.calls.clear()
        model.sendFiles(listOf(Opened("a.txt", 5, 40), Opened("b.txt", 0, 41)), "c.txt")
        assertEquals(listOf("sendFiles [a.txt, b.txt] [5, 0] [40, 41]"), engine.calls)
        assertEquals("c.txt", model.remote!!.unread)
        model.sendFiles(emptyList(), null)
        assertEquals(1, engine.calls.size)
        assertNull(model.remote!!.unread)
    }

    @Test
    fun filesGoToAPcThatIsNotShown() {
        val files = listOf(Opened("a.txt", 5, 40))
        assertTrue(model.giveFiles("a", files, "c.txt", more = true))
        assertEquals(listOf("giveFiles a [a.txt] [5] [40]"), engine.calls)
        assertEquals(listOf(R.string.files_not_sent, R.string.files_many), model.unsent.map { it.id })
        assertTrue(model.giveFiles("a", files, null, more = false))
        assertEquals("the new ones count", emptyList<Words>(), model.unsent)
        engine.calls.clear()
        assertFalse("nothing could be opened", model.giveFiles("a", emptyList(), "c.txt", more = false))
        assertFalse("it is gone from the list, so the caller closes the files", model.giveFiles("z", files, null, more = false))
        assertEquals(R.string.failed, model.unsent.single().id)
        model.on(Event.Post(List(MAX_WAITING) { giving("$it") }))
        assertFalse(model.giveFiles("a", files, null, more = false))
        assertEquals(R.string.post_busy, model.unsent.single().id)
        assertEquals(emptyList<String>(), engine.calls)
        model.on(signedOut)
        assertEquals("the next person is told nothing", emptyList<Words>(), model.unsent)
    }

    @Test
    fun filesForThePcOnTheScreenAlsoTakeTheSecondDoorIfItHasOne() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        model.on(Event.Displays(emptyList(), 1, files = true, door = true))
        model.on(Event.Displays(emptyList(), 1))
        engine.calls.clear()
        assertTrue(model.sendFiles(listOf(Opened("a.txt", 5, 40)), null))
        assertEquals(listOf("giveFiles a [a.txt] [5] [40]"), engine.calls)
        model.leave()
        assertFalse("no PC is shown any more", model.sendFiles(listOf(Opened("a.txt", 5, 40)), null))
    }

    private fun giving(id: String) = Giving(id, Goal("a", "Office"), Phase.Moving, null, "a.txt", 1, 1, 0, 5, null, null)
    private fun given(id: String, end: End = End.Done, why: Reason? = null) =
        Given(id, Goal("a", "Office"), 7, end, why, "a.txt", 1, 5, 0, null, 0, again = end == End.Failed)

    @Test
    fun onlyWhatEndsWhileTheAppIsThereIsNews() {
        val old = given("1", End.Failed, Reason.Closed)
        model.on(Event.Post(listOf(giving("2"), giving("3"), giving("4")), listOf(old)))
        assertEquals(emptySet<String>(), model.ends)
        val here = given("3", End.Cancelled)
        val there = given("4", End.Cancelled, Reason.Cancelled)
        model.on(Event.Post(emptyList(), listOf(there, here, given("2"), old)))
        assertEquals("whoever cancelled it here knows it", setOf("2", "4"), model.ends)
        assertEquals("another page or a turned phone finds the same", listOf("2", "4"), model.post.past.filter { it.id in model.ends }.map { it.id }.sorted())
        model.putAway("4")
        model.on(Event.Post(emptyList(), listOf(there, here, given("2"), old)))
        assertEquals("it does not come back", setOf("2"), model.ends)

        engine.calls.clear()
        model.giveAgain("1")
        model.on(Event.Post(listOf(giving("1")), listOf(given("2"))))
        model.on(Event.Post(emptyList(), listOf(given("1", End.Failed, Reason.Full), given("2"))))
        assertEquals("the same one ended again", setOf("1", "2"), model.ends)
        model.cancelGiving("5")
        model.pauseGiving("5", true)
        model.giveAnyway("5")
        model.clearFiles()
        model.on(Event.Post())
        assertEquals(emptySet<String>(), model.ends)
        assertEquals(listOf("giveAgain 1", "cancelGiving 5", "pauseGiving 5 true", "giveAnyway 5", "clearFiles"), engine.calls)
    }

    private class FakePorter : Porter {
        val calls = mutableListOf<String>()
        var allowed = true
        override fun carry(job: Giving) = allowed.also { calls += "carry ${job.id}" }
        override fun rest() { calls += "rest" }
        override fun tell(past: Given) { calls += "tell ${past.id}" }
        override fun came() { calls += "came" }
    }

    /** A clock that somebody turns. */
    private class Hours : Clock {
        override var now = 0L
        override val today get() = now
        private var waits = listOf<Pair<Long, () -> Unit>>()
        override fun later(time: Long, what: () -> Unit): () -> Unit {
            val one = now + time to what
            waits += one
            return { waits -= one }
        }
        fun turn(time: Long) {
            now += time
            val due = waits.filter { it.first <= now }
            waits -= due.toSet()
            due.forEach { it.second() }
        }
    }

    private fun waiting(id: String, why: Holds? = Holds.Away) = giving(id).copy(step = Phase.Waiting, why = why)

    @Test
    fun theAppStaysAliveWhileFilesMoveAndForAMomentWhileTheyWait() {
        val porter = FakePorter()
        val clock = Hours()
        val carrying = Carrying(porter, clock)
        carrying.on(Event.Post())
        assertEquals(emptyList<String>(), porter.calls)
        carrying.on(Event.Post(listOf(waiting("1"), giving("2"))))
        assertEquals("what moves is shown", listOf("carry 2"), porter.calls)
        assertTrue(carrying.on)
        clock.turn(10 * WAITS)
        carrying.on(Event.Post(listOf(waiting("1"))))
        clock.turn(WAITS - 1)
        assertTrue("the time begins when nothing moves any more", carrying.on)
        carrying.on(Event.Post(listOf(waiting("1"))))
        clock.turn(1)
        assertFalse("nobody knows whether that PC ever comes", carrying.on)
        assertEquals("rest", porter.calls.last())
        carrying.on(Event.Post(listOf(waiting("1"))))
        assertFalse("the same one gets no more time", carrying.on)
        carrying.on(Event.Post(listOf(waiting("1"), waiting("3"))))
        assertTrue(carrying.on)
        clock.turn(WAITS)
        assertFalse(carrying.on)
        carrying.again()
        assertTrue("somebody looks, so it is tried again", carrying.on)
        carrying.on(Event.Post(listOf(waiting("1", Holds.Paused), waiting("3", Holds.Older))))
        assertFalse("these wait for a person or for days", carrying.on)
        porter.allowed = false
        carrying.on(Event.Post(listOf(giving("4"))))
        assertFalse("Android does not allow it", carrying.on)
        carrying.on(Event.Post())
        assertFalse(carrying.on)
    }

    @Test
    fun aMessageComesOnlyWhileNobodyLooks() {
        val porter = FakePorter()
        val model = Model(engine, google, Choices(saved), { Glass(2712, 120) }, copied::add, true, carrying = Carrying(porter, NoClock)) { true }
        model.on(Event.Post(listOf(giving("1"), giving("2"), giving("3").copy(out = false)), listOf(given("0"))))
        model.back()
        model.on(Event.Post(listOf(giving("2"), giving("3")), listOf(given("1"), given("0"))))
        model.away()
        model.sharing(true)
        model.on(Event.Post(listOf(giving("3")), listOf(given("2"), given("1"), given("0"))))
        model.sharing(false)
        assertFalse(porter.calls.any { it.startsWith("tell") })
        model.on(Event.Post(emptyList(), listOf(given("3").copy(out = false), given("2"), given("1"), given("0"))))
        assertEquals("the gallery hears only of what came", listOf("came", "tell 3"), porter.calls.filter { it.startsWith("tell") || it == "came" })
    }

    @Test
    fun whoeverSharesAFileAsksThePcsAndHearsNothingOfTheConnectedOne() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        model.away()
        engine.calls.clear()
        model.sharing(true)
        model.sharing(false)
        assertEquals(listOf("look true", "look false"), engine.calls)
    }

    @Test
    fun anotherAppCannotNameAFileOfNodeDesk() {
        val mine = "dev.nodedesk.app"
        assertTrue(foreign("content", "media", mine))
        assertTrue("a second person on the phone", foreign("content", "10@media", mine))
        for ((scheme, authority) in listOf(
            "file" to "", "file" to null, null to null, "content" to null, "content" to "", "content" to "$mine.copied", "content" to "0@$mine.copied", "https" to "example.com",
        )) assertFalse("$scheme $authority", foreign(scheme, authority, mine))
    }

    private fun line(who: Who, text: String, first: Boolean = false) = Event.HelperLine(first, who, text)

    @Test
    fun theHelperOfThePcDoesWhatThePersonSays() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        val remote = model.remote!!
        assertNull("an older PC has none", remote.helper)
        model.on(Event.Helper(HelperState.Ready))
        assertFalse(remote.helperOpen)
        engine.calls.clear()
        model.tell(" Open the \ud83d mail ")
        assertEquals("half characters cannot be sent", listOf(Say.tell("Open the ? mail")), engine.calls)
        model.on(line(Who.Person, "Open the mail", first = true))
        model.on(Event.Helper(HelperState.Working))
        model.on(line(Who.Step, "Clicks"))
        model.on(Event.Helper(HelperState.Paused))
        model.on(Event.Helper(HelperState.Working))
        assertFalse("only what it does at the moment is shown", remote.helperOpen)
        model.on(line(Who.Helper, "Shall I answer it?"))
        assertFalse("it still works", remote.asked)
        model.on(Event.Helper(HelperState.Ready))
        assertTrue(remote.asked)
        assertTrue("the person sees how it ended", remote.helperOpen)
        assertEquals(3, remote.said.size)
        model.on(line(Who.Person, "Something else", first = true))
        assertEquals(listOf("Something else"), remote.said.map { it.text })
        link(LinkState.Reconnecting)
        assertEquals("the last words stay until the PC is there again", 1, remote.said.size)
        link(LinkState.Connected)
        repeat(400) { model.on(line(Who.Step, "$it")) }
        assertEquals("the oldest ones are forgotten", listOf("100", "399"), listOf(remote.said.first().text, remote.said.last().text))
    }

    @Test
    fun whatThePersonSpeaksCanBeChangedBeforeItIsSent() {
        model.heard("nobody is there")
        model.connect("a")
        engine.calls.clear()
        val remote = model.remote!!
        model.listen()
        model.heard("open the mail")
        assertEquals("the PC is quiet in the meantime", listOf(Say.sound(false), Say.sound(true)), engine.calls)
        model.heard(null)
        model.heard("and read it to me")
        assertEquals("open the mail and read it to me", remote.draft)
    }

    @Test
    fun aPhoneThatCannotSaveIsNotAsked() {
        val old = Model(engine, google, Choices(saved), { Glass(2712, 120) }, copied::add, false) { true }
        old.connect("a")
        old.on(Event.Link(LinkState.Connecting, null))
        old.on(Event.Offer(1, listOf(Listed("a.txt", 5)), folders = true, more = false))
        assertNull(old.remote!!.offer)
    }

    @Test
    fun whatTheEngineRemembersIsThereAtOnce() = assertEquals(signedIn, model.account)

    @Test
    fun theFirstPageAlreadyKnowsWhatThePcsSaidLast() {
        val json = """{"e":"account","state":"in","email":"ann@example.com","problem":null,"name":"Phone","asking":false,""" +
            """"devices":[{"id":"a","name":"Office","platform":"windows","used":5,"here":null,"last":{"here":"yes","at":900},"seen":900}]}"""
        val first = Model(FakeEngine(json), google, Choices(saved), { Glass(2712, 120) }, copied::add, true) { true }
        val pc = first.account.devices.single()
        assertEquals(Last(Here.Yes, 900), pc.last)
        assertEquals(Page.Home, first.page)
        assertEquals("nobody has called or answered yet", Status(Mark.Old, R.string.here_seen, 900), status(pc, first.online, internet(first.online, first.account)))
        assertFalse(first.refreshing)
    }

    @Test
    fun aRefreshEndsWhenEveryPcHasAnswered() {
        model.refresh()
        assertEquals("refresh", engine.calls.last())
        assertTrue(model.refreshing)
        model.on(signedIn.copy(asking = true))
        assertTrue(model.refreshing)
        model.on(signedIn)
        assertFalse(model.refreshing)
        model.on(signedIn.copy(asking = true))
        assertFalse("the first round after opening is not a refresh", model.refreshing)
        model.refresh()
        model.refreshed()
        assertFalse("it took too long", model.refreshing)
        model.refresh()
        model.connect("a")
        assertFalse("nobody looks at the list any more", model.refreshing)
        model.leave()
        model.refresh()
        model.on(signedOut)
        assertFalse(model.refreshing)
    }

    @Test
    fun theLookIsKept() {
        assertFalse("our own colours at first", model.choices.wallpaper)
        assertTrue(model.choices.vibration)
        model.choices.wallpaper = true
        model.choices.vibration = false
        val again = Choices(saved)
        assertTrue(again.wallpaper)
        assertFalse(again.vibration)
    }

    @Test
    fun signingInAsksThePersonOnce() {
        model.on(signedOut)
        engine.calls.clear()
        model.signIn()
        assertEquals(AccountState.Opening, model.account.state)
        val sender = IntentSender::class.java.getDeclaredConstructor().apply { isAccessible = true }.newInstance()
        val sheet = IntentSenderRequest.Builder(sender).build()
        google.waits!!(Answer.Ask(sheet))
        assertSame(sheet, model.sheet)
        model.sheetOpens()
        assertNull("a turned phone must not open it again", model.sheet)
        google.closed = Answer.Allowed
        assertEquals("nothing is allowed yet", emptyList<String>(), engine.calls)
        model.sheetClosed(ActivityResult(-1, null))
        assertEquals(listOf("signIn"), engine.calls)
        model.on(signedIn)
        assertEquals(signedIn, model.account)
    }

    @Test
    fun theReasonForNotBeingSignedInIsShown() {
        model.on(signedOut)
        for (answer in listOf(Answer.Refused(Problem.Cancelled), Answer.Refused(Problem.Failed))) {
            model.signIn()
            assertNull("a new try has no problem yet", model.account.problem)
            google.waits!!(answer)
            assertEquals(signedOut.copy(problem = answer.problem), model.account)
        }
        // The network got lost while the sheet was open.
        model.network(false)
        google.waits!!(Answer.Refused(Problem.Cancelled))
        assertEquals(Problem.Cancelled, model.account.problem)
        google.waits!!(Answer.Refused(Problem.Failed))
        assertEquals(signedOut.copy(problem = Problem.NoInternet), model.account)
    }

    @Test
    fun whoDoesNotWantToWaitIsNotSignedInLater() {
        model.on(signedOut)
        model.signIn()
        model.stopSigningIn()
        engine.calls.clear()
        google.waits!!(Answer.Allowed)
        assertEquals(signedOut, model.account)
        assertEquals(emptyList<String>(), engine.calls)
    }

    @Test
    fun withoutANetworkGoogleIsNotAsked() {
        model.on(signedOut)
        model.network(false)
        model.signIn()
        assertNull(google.waits)
        assertEquals(Problem.NoInternet, model.account.problem)
        model.network(true)
        assertNull("it is not true any more", model.account.problem)
    }

    @Test
    fun whoIsSignedOutDoesNotSeeThePcAnyMore() {
        model.connect("a")
        model.wish = Wish(office, true)
        engine.calls.clear()
        model.on(signedOut.copy(problem = Problem.Removed))
        assertEquals(Page.Home, model.page)
        assertNull(model.remote)
        assertNull(model.wish)
        assertEquals(listOf("disconnect"), engine.calls)
        assertEquals(Problem.Removed, model.account.problem)
    }

    @Test
    fun theListIsOnlyReadMoreOftenWhileSomebodySeesIt() {
        val looks = listOf<Pair<String, () -> Unit>>(
            "true" to { model.back() }, "" to { model.on(signedIn) }, "false" to { model.open(Page.Settings) }, "true" to { model.open(Page.Home) },
            "false" to { model.connect("a") }, "" to { model.away() }, "" to { model.back() }, "true" to { model.leave() },
            "false" to { model.on(signedOut) }, "" to { model.away() }, "" to { model.on(signedIn) }, "true" to { model.back() },
        )
        for ((n, look) in looks.withIndex()) {
            engine.calls.clear()
            look.second()
            assertEquals("step $n", look.first, engine.calls.filter { it.startsWith("look") }.joinToString { it.substringAfter(' ') })
        }
    }

    @Test
    fun aChangeWaitsForItsAnswer() {
        val wish = Wish(office, false)
        model.wish = wish
        model.rename(" Home ")
        assertEquals("rename a Home", engine.calls.last())
        model.on(Event.Changed("b", null))
        assertTrue("that was the answer to something else", wish.busy)
        model.on(Event.Changed("a", Problem.Failed))
        assertFalse(wish.busy)
        assertEquals(Problem.Failed, wish.problem)
        model.rename("Home")
        assertNull("a new try has no problem yet", wish.problem)
        model.on(Event.Changed("a", null))
        assertNull(model.wish)
        model.wish = Wish(office, true)
        model.remove()
        assertEquals("remove a", engine.calls.last())
    }

    @Test
    fun whoCancelsAChangeStopsIt() {
        model.wish = Wish(office, true)
        engine.calls.clear()
        model.dropWish()
        assertNull(model.wish)
        assertEquals("nothing has begun", emptyList<String>(), engine.calls)
        model.wish = Wish(office, true)
        model.remove()
        model.dropWish()
        assertNull(model.wish)
        assertEquals(listOf("remove a", "cancelChange"), engine.calls)
        // The person begins something else before the answer to the first one is here.
        val next = Wish(office, false)
        model.wish = next
        model.rename("Home")
        model.on(Event.Changed("a", Problem.Cancelled))
        assertTrue("that was the answer to the first one", next.busy)
        assertNull(next.problem)
        model.on(Event.Changed("a", null))
        assertNull(model.wish)
    }

    @Test
    fun withoutHeadphonesThePcIsSilentUntilThePersonWantsItsSound() {
        model.unplugged()
        assertTrue("nothing plays", model.choices.sound)
        assertNull(model.notice)
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        engine.calls.clear()
        model.unplugged()
        assertEquals(listOf(Say.sound(false)), engine.calls)
        assertFalse("the toolbar shows it", model.choices.sound)
        assertEquals(R.string.notice_unplugged, model.notice)
        model.notice = null
        model.unplugged()
        assertNull("once is enough", model.notice)
        assertTrue("it is not a choice for ever", Choices(saved).sound)
        model.sound(true)
        assertEquals(listOf(Say.sound(false), Say.sound(true)), engine.calls)
    }

    @Test
    fun aPhoneIsAlwaysTheSameMachine() = assertEquals("fb8e20fc2e4c3f24", machine("a", "b"))

    @Test
    fun aMissingTokenHasAReason() {
        assertEquals("a Wi-Fi without internet", NO_INTERNET, noToken(null, internet = false))
        assertEquals(NO_INTERNET, noToken(7, internet = true))
        assertEquals("Google does not answer", NO_INTERNET, noToken(15, internet = true))
        assertNull(noToken(8, internet = true))
        assertNull(noToken(null, internet = true))
    }

    @Test
    fun theNumbersOfGoogleMeanSomething() {
        assertEquals(Answer.Refused(Problem.Cancelled), refused(16))
        assertEquals(Answer.Refused(Problem.NoInternet), refused(7))
        assertEquals(Answer.Refused(Problem.NoServices), refused(17))
        assertEquals("a wrong key, for example", Answer.Refused(Problem.Unavailable), refused(10))
        assertEquals(Answer.Refused(Problem.Failed), refused(8))
    }

    @Test
    fun theLastWordsOfTheOldConnectionDoNotCloseTheNewOne() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        model.leave()
        model.connect("a")
        link(LinkState.Ended, Why.Closed)
        assertEquals(Page.Remote, model.page)
        link(LinkState.Connecting)
        link(LinkState.Ended, Why.Removed)
        assertEquals(Why.Removed, model.remote?.why)
        assertEquals(Page.Remote, model.page)
    }

    /** While the engine still opens, it keeps what the person does and then does all of it at once. */
    @Test
    fun aPcThatWasLeftBeforeTheEngineWasThereDoesNotCloseTheNextOne() {
        model.connect("a")
        model.leave()
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Ended, Why.Closed)
        assertEquals(Page.Remote, model.page)
        link(LinkState.Connecting)
        link(LinkState.Connected)
        assertEquals(LinkState.Connected, model.remote?.link)
        link(LinkState.Ended, Why.Closed)
        assertEquals("this is the end of the one that is shown", Page.Home, model.page)
    }

    @Test
    fun leavingGoesBackToTheList() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Ended, Why.Closed)
        assertEquals(Page.Home, model.page)
        assertNull(model.remote)
    }

    @Test
    fun choicesAreKeptAndToldToTheNextPc() {
        model.quality(Quality.Saver)
        model.sound(false)
        engine.calls.clear()
        Model(engine, google, Choices(saved), { Glass(100, 60) }, {}, true) { true }.connect("a")
        assertEquals("connect a 100 100 60 false", engine.calls[0])
        assertTrue(engine.calls[1].contains("saver"))
    }

    @Test
    fun whatAnotherPhoneHasChosenGoesToTheOpenPc() {
        model.connect("a")
        link(LinkState.Connected)
        engine.calls.clear()
        engine.settings = """{"on":true,"all":{"phone.quality":"sharp","phone.opens":false,"phone.shade":"Light"}}"""
        model.on(Event.Settings)
        assertEquals(listOf(Say.quality(Quality.Sharp), Say.fields(false)), engine.calls)
        assertEquals(Shade.Light, model.choices.shade)
        engine.calls.clear()
        model.on(Event.Settings)
        assertEquals("it is the same", emptyList<String>(), engine.calls)
    }

    @Test
    fun aNetworkThatCostsGetsLessData() {
        model.quality(Quality.Sharp)
        model.connect("a")
        link(LinkState.Connected)
        engine.calls.clear()
        fun said() = engine.calls.filter { "quality" in it }.also { engine.calls.clear() }
        model.metered(true)
        assertEquals("nobody wanted that", emptyList<String>(), said())
        model.thrifty(true)
        assertEquals(listOf(Say.quality(Quality.Saver)), said())
        model.metered(false)
        assertEquals("what was chosen comes back", listOf(Say.quality(Quality.Sharp)), said())
        model.metered(true)
        model.quality(Quality.Auto)
        assertEquals("whoever chooses now means now", listOf(Say.quality(Quality.Saver), Say.quality(Quality.Auto)), said())
        model.metered(false)
        assertEquals("it is the same", emptyList<String>(), said())
        model.metered(true)
        assertEquals("only until the network is another one", Quality.Saver, model.quality)
        assertEquals("the choice itself stays", Quality.Auto, model.choices.quality)
        engine.calls.clear()
        model.connect("a")
        assertEquals("also for the next connection", listOf(Say.quality(Quality.Saver)), said())
    }

    @Test
    fun everySettingIsKeptAndCanBePutBack() {
        fun all(it: Choices) = listOf(
            it.touchpad, it.feel, it.pointerSize, it.actions(false), it.actions(true), it.vibration, it.quality, it.fills, it.turning, it.awake, it.opens,
            it.extras, it.sound, it.hears, it.microphone, it.tools, it.shortcuts, it.buttonSize, it.buttonRight, it.buttonDown, it.wallpaper,
            it.keyboard, it.through, it.alphabet, it.thrifty, it.shade,
        )
        val choices = model.choices
        val first = all(choices)
        assertEquals("the person knows it", true, choices.firstTime("touch"))
        choices.run {
            touchpad = false
            pointerSpeed = 2.25f
            faster = false
            pointerSize = PointerSize.Large
            hold = 0.7f
            slip = 12f
            scrollSpeed = 0.5f
            scrollReversed = true
            keep(Mine(name = "Notes", held = setOf(Vk.CTRL), key = 'K'.code))
            action(false, Gesture.Hold, Action.Keyboard)
            action(true, Gesture.TwoLeft, mine.single())
            action(true, Gesture.Down, Action.Desktop)
            vibration = false
            quality = Quality.Sharp
            fills = true
            turning = Turning.Lying
            awake = false
            opens = false
            keyboard = KeyboardKind.SeeThrough
            through = 0.4f
            alphabet = Alphabet.Turkish
            extra(Extra.F, false)
            sound = false
            hears = Hears.Held
            microphone = false
            tools(listOf(Tool.Sound, Tool.Keyboard))
            shortcuts(listOf(Tool.Paste, mine.single(), Tool.Settings))
            buttonSize = ButtonSize.Large
            buttonRight = false
            buttonDown = 0.1f
            wallpaper = true
            thrifty = true
            shade = Shade.Light
        }
        val changed = all(choices)
        first.zip(changed).forEachIndexed { n, (before, now) -> assertFalse("$n", before == now) }
        assertEquals(Feel(2.25f, false, 0.5f, true, 700, 12f), choices.feel)
        assertEquals("after a restart", changed, all(Choices(saved)))
        model.putBack()
        assertFalse("whoever turned the microphone off is not heard because of this", choices.microphone)
        choices.microphone = true
        assertEquals(first, all(choices))
        assertEquals(first, all(Choices(saved)))
        assertEquals("what the person has made is no setting", listOf("Notes"), Choices(saved).mine.map { it.name })
        assertFalse("nothing has to be explained again", Choices(saved).firstTime("touch"))
    }

    /** Until preview.10 a phone began with Touch and only saved what somebody chose. */
    @Test
    fun whoNeverChoseHowTheFingersWorkGetsTheTouchpadAndItsHelpOnce() {
        saved.map += "knows.touch" to true
        val never = Choices(saved)
        assertTrue(never.touchpad)
        assertTrue("this way is new to the person", never.newToFingers)
        assertTrue("whoever left before closing the help has not read it", Choices(saved).newToFingers)
        never.knowsFingers()
        assertFalse(Choices(saved).newToFingers)
        saved.map.clear()
        saved.map += mapOf("touchpad" to false, "knows.touch" to true)
        assertFalse("who chose Touch keeps it", Choices(saved).touchpad)
        assertFalse(Choices(saved).newToFingers)
        saved.map.clear()
        saved.map += mapOf("touchpad" to true, "knows.touchpad" to true)
        assertFalse("who knows the touchpad is not told again", Choices(saved).newToFingers)
    }

    @Test
    fun whatIsSavedAndMakesNoSenseIsNotUsed() {
        saved.map += mapOf(
            "pointerSpeed" to 99f, "hold" to "soon", "pointerSize" to "Huge", "touchActions" to "Hold=Dance,Fly=Copy,,TwoTap=Undo", "tools" to "Teapot,Sound,Sound",
            "extraKeys" to "", "slip" to Float.NaN, "shortcuts" to "Fill,Files,Teapot,Paste,Fill,Settings,RightClick",
        )
        val choices = Choices(saved, 0.5f)
        assertEquals(Feel(hold = 500), choices.feel)
        assertEquals(PointerSize.Medium, choices.pointerSize)
        assertEquals(FIRST + (Gesture.TwoTap to Action.Undo), choices.actions(false))
        assertEquals("the keyboard never goes", listOf(Tool.Keyboard, Tool.Sound), choices.tools)
        assertEquals("nobody needs extra keys", emptySet<Extra>(), choices.extras)
        assertEquals("four that can be there", listOf(Tool.Fill, Tool.Paste, Tool.Settings, Tool.RightClick), choices.shortcuts)
        choices.shortcuts(emptyList())
        assertEquals("nobody needs shortcuts either", emptyList<Tool>(), Choices(saved).shortcuts)
    }

    /** Android offers up to 1.5 seconds to people with unsteady hands. */
    @Test
    fun theLongestTimeForHoldingCanBeChosenAgain() {
        val choices = Choices(saved, 1.5f)
        choices.hold = snap(0.7f, HOLDS, 0.05f)
        choices.hold = snap(1.5f, HOLDS, 0.05f)
        assertEquals(1500, Choices(saved, 0.4f).feel.hold)
    }

    @Test
    fun aSettingCountsAtOnceOnThePcThatIsShown() {
        engine.calls.clear()
        model.quality(Quality.Sharp)
        model.opens(false)
        model.putBack()
        assertEquals("no PC is there", emptyList<String>(), engine.calls)
        model.opens(false)
        model.connect("a")
        assertFalse("off means that the PC never looks", Say.fields(true) in engine.calls || Say.fields(false) in engine.calls)
        engine.calls.clear()
        model.opens(true)
        assertEquals(listOf(Say.fields(true)), engine.calls)
        engine.calls.clear()
        model.putBack()
        assertEquals(listOf(Say.quality(Quality.Auto), Say.sound(true), Say.quiet(false), Say.fields(true)), engine.calls)
    }

    @Test
    fun thePcIsSilentFromTheStartIfThePersonWantsThat() {
        model.connect("a")
        assertFalse("nobody has asked for that", Say.quiet(true) in engine.calls)
        engine.calls.clear()
        model.silentPc(true)
        assertEquals(listOf(Say.quiet(true)), engine.calls)
        model.leave()
        engine.calls.clear()
        model.silentPc(true)
        assertEquals("no PC is there", emptyList<String>(), engine.calls)
        model.connect("a")
        assertTrue(Say.quiet(true) in engine.calls)
    }

    @Test
    fun aPcThatSleepsIsWokenUntilThereIsAConnection() {
        model.connect("a")
        val remote = model.remote!!
        model.on(Event.Link(LinkState.Connecting, null))
        assertEquals(R.string.connecting, sentence(remote))
        model.on(Event.Waking)
        assertEquals(R.string.waking, sentence(remote))
        model.on(Event.Link(LinkState.Ended, Why.Unreachable))
        assertEquals(R.string.not_woken, sentence(remote))
        model.connect("a")
        val again = model.remote!!
        model.on(Event.Link(LinkState.Connecting, null))
        model.on(Event.Waking)
        model.on(Event.Link(LinkState.Connected, null))
        model.on(Event.Waking)
        assertFalse(again.waking)
        model.on(Event.Link(LinkState.Ended, Why.Off))
        assertEquals(R.string.off, sentence(again))
    }

    @Test
    fun theScreenOfThePcIsBlackUntilSomebodyThereWantsItBack() {
        model.dark(true)
        assertEquals("no PC is there", emptyList<String>(), engine.calls)
        model.connect("a")
        val remote = model.remote!!
        model.on(Event.Link(LinkState.Connecting, null))
        model.on(Event.Link(LinkState.Connected, null))
        assertFalse(remote.dims)
        model.on(Event.Displays(emptyList(), 1, dark = true))
        assertTrue(remote.dims)
        engine.calls.clear()
        model.dark(true)
        assertEquals(listOf(Say.dark(true)), engine.calls)
        model.on(Event.Dark(false))
        assertEquals(R.string.notice_not_dark, model.notice)
        assertEquals(Dark.Off, remote.dark)
        model.dark(true)
        model.on(Event.Dark(true))
        assertEquals(R.string.notice_dark, model.notice)
        model.on(Event.Link(LinkState.Reconnecting, null))
        model.on(Event.Link(LinkState.Connected, null))
        assertEquals("the engine asks again", Dark.Asked, remote.dark)
        model.on(Event.Dark(true))
        model.on(Event.Dark(false))
        assertEquals(R.string.notice_lit, model.notice)
        assertEquals(Dark.Off, remote.dark)
        model.dark(true)
        model.dark(false)
        model.notice = null
        model.on(Event.Dark(false))
        assertNull("the person knows that", model.notice)
        model.leave()
        model.connect("a")
        assertEquals("nobody has asked for it again", Dark.Off, model.remote!!.dark)
    }

    @Test
    fun theScreenOfThePcSuitsThePhoneAsLongAsThePersonWantsIt() {
        val (wide, high, small) = listOf(Space(2184, 1968, 367), Space(1968, 2184, 367), Space(1080, 2424, 420))
        val pc = Event.Displays(emptyList(), 1, fit = true)
        val now = Event.Fit(true, size = Size(1920, 1440), scale = 175, sizes = listOf(Size(1920, 1440)), scales = listOf(100, 175))
        fun said() = engine.calls.filter { "\"fit\"" in it }.also { engine.calls.clear() }
        fun open() {
            model.connect("a")
            model.on(Event.Link(LinkState.Connecting, null))
            model.on(Event.Link(LinkState.Connected, null))
            model.on(pc)
        }
        model.suits(Suits.Never)
        open()
        val remote = model.remote!!
        assertTrue(remote.fits)
        model.room(wide)
        assertEquals("nobody wants it", emptyList<String>(), said())
        model.on(now)
        assertEquals(Fitting.Off, remote.fit)
        model.suits(Suits.Always)
        assertEquals(listOf(Say.fit(wide)), said())
        assertEquals(Fitting.Asked, remote.fit)
        model.on(now)
        assertEquals(Fitting.On to now, remote.fit to remote.fitted)
        assertNull("the person sees it", model.notice)

        // What the person has chosen stays when the phone is turned, but not when it is folded.
        model.size(Size(1600, 1200))
        model.scale(100)
        assertEquals(listOf(Say.fit(wide, Size(1600, 1200)), Say.fit(wide, Size(1600, 1200), 100)), said())
        model.room(high)
        model.room(high)
        assertEquals(listOf(Say.fit(high, Size(1600, 1200), 100)), said())
        model.room(small)
        assertEquals(listOf(Say.fit(small)), said())

        // The engine itself asks again after a break. At the next connection the phone does.
        model.on(Event.Link(LinkState.Reconnecting, null))
        model.on(Event.Link(LinkState.Connected, null))
        model.on(pc)
        assertEquals(emptyList<String>(), said())
        model.leave()
        open()
        assertEquals(listOf(Say.fit(small)), said())
        val next = model.remote!!
        model.on(Event.Fit(false, taken = true))
        assertEquals(Fitting.Off to R.string.notice_fit_taken, next.fit to model.notice)
        model.suits(Suits.Always)
        model.on(Event.Fit(false))
        assertEquals(R.string.notice_not_fit, model.notice)
        model.suits(Suits.Always)
        model.on(now)
        said()
        model.notice = null
        model.suits(Suits.Never)
        model.on(Event.Fit(false))
        assertEquals(listOf(Say.unfit()), said())
        assertNull("the person knows that", model.notice)
        model.leave()
        open()
        assertEquals("off stays off", emptyList<String>(), said())
    }

    @Test
    fun aScreenThatNobodySeesSuitsThePhoneByItself() {
        val room = Space(2712, 1220, 446)
        val now = Event.Fit(true, size = Size(2000, 900), scale = 150, sizes = listOf(Size(2000, 900)), scales = listOf(100, 150))
        fun said() = engine.calls.filter { "\"fit\"" in it }.also { engine.calls.clear() }
        assertEquals(Suits.Unseen, model.choices.suits)
        model.room(room)
        model.connect("a")
        assertEquals("before the PC has answered", listOf(Say.fit(room, unseen = true)), said())
        model.on(Event.Link(LinkState.Connecting, null))
        model.on(Event.Link(LinkState.Connected, null))
        model.on(Event.Displays(emptyList(), 1, fit = true))
        assertEquals("once is enough", emptyList<String>(), said())
        val remote = model.remote!!
        // The screen there is a real one. Then somebody closes the lid, and opens it again.
        model.on(Event.Fit(false))
        assertEquals(Fitting.Off to null, remote.fit to model.notice)
        model.on(now)
        assertEquals(Fitting.On to now, remote.fit to remote.fitted)
        model.on(Event.Fit(false))
        assertEquals(Fitting.Off to null, remote.fit to model.notice)
        model.suits(Suits.Always)
        assertEquals("only the new wish, because the answer to another one would count as a no", listOf(Say.fit(room)), said())
        model.on(now)
        assertEquals(Fitting.On, remote.fit)
        model.suits(Suits.Unseen)
        assertEquals(listOf(Say.unfit(), Say.fit(room, unseen = true)), said())
        model.suits(Suits.Never)
        assertEquals(listOf(Say.unfit()), said())
        model.on(now)
        assertEquals("the answer came too late", Fitting.Off, remote.fit)
    }

    @Test
    fun aPhoneThatWasOnlyTurnedIsStillTheSame() {
        val room = Space(2184, 1968, 367)
        assertTrue(room.like(Space(1968, 2184, 367)))
        assertTrue("a bar came", room.like(Space(2184, 1880, 367)))
        assertFalse("folded", room.like(Space(1080, 2424, 420)))
        assertFalse("half open", room.like(Space(1968, 1080, 367)))
        assertEquals(listOf(367, 420, 420, 420), listOf(367f to 420, 0f to 420, 72f to 420, Float.NaN to 420).map { (real, usual) -> dots(real, usual) })
    }

    @Test
    fun theLockOfThePhoneOpensBeforeAPcDoes() {
        var hasLock = true
        val model = Model(engine, google, Choices(saved), { Glass(100, 60) }, {}, true, hasLock = { hasLock }) { true }
        fun connects() = engine.calls.count { it.startsWith("connect") }.also { engine.calls.clear() }
        fun answers(opened: Boolean) {
            assertTrue(model.unlocking)
            model.lockShown()
            assertFalse(model.unlocking)
            model.lockClosed(opened)
        }
        model.on(signedIn)
        model.choose("a")
        assertEquals("it is off at first", 1, connects())
        model.leave()

        model.locked(true)
        answers(false)
        assertFalse("nobody can lock themselves out", model.choices.locked)
        model.locked(true)
        answers(true)
        assertTrue(Choices(saved).locked)

        model.choose("a")
        assertEquals(0, connects())
        answers(false)
        assertEquals(0, connects())
        assertNull(model.remote)
        model.choose("a")
        answers(true)
        assertEquals(1, connects())
        model.lockClosed(true)
        assertEquals("one lock opens one PC", 0, connects())
        model.away()
        model.back()
        assertEquals("it goes on without asking", 1, connects())
        model.leave()

        model.putBack()
        assertTrue("whoever cannot open it cannot get rid of it", model.choices.locked)
        model.locked(false)
        answers(false)
        assertTrue(model.choices.locked)
        hasLock = false
        model.looksForLock()
        assertFalse(model.lockable)
        model.choose("a")
        assertEquals("Android has taken it away from somebody who knew it", 1, connects())
    }

    @Test
    fun aFieldForTextReachesThePicture() {
        model.connect("a")
        val fields = mutableListOf<Area?>()
        model.remote!!.field = { fields += it }
        model.on(Event.Field(null))
        link(LinkState.Connecting)
        model.on(Event.Field(Area(1, 2, 3, 4)))
        model.on(Event.Field(null))
        assertEquals("the first one was about the connection before", listOf(Area(1, 2, 3, 4), null), fields)
    }

    @Test
    fun copiedTextArrivesAndIsExplainedOnce() {
        model.connect("a")
        link(LinkState.Connecting)
        model.on(Event.Clipboard("one"))
        assertEquals(R.string.notice_copied, model.notice)
        model.notice = null
        model.on(Event.Clipboard("two"))
        assertNull(model.notice)
        assertEquals(listOf("one", "two"), copied)
    }

    @Test
    fun aPictureIsPastedAsSoonAsThePcHasIt() {
        connected()
        model.on(Event.Displays(emptyList(), 1, copied = true))
        assertNull(model.apart(picture = true))
        val pressed = mutableListOf<Int>()
        fun picture(n: Int) = Pasting { pressed += n }.also(model::wantsToPaste)
        val first = picture(1)
        assertEquals(R.string.notice_picture, model.notice)
        engine.calls.clear()
        model.give(first, ByteArray(7))
        assertEquals(listOf("copied 7"), engine.calls)
        assertEquals("the keys would paste what was there before", emptyList<Int>(), pressed)
        model.send(Input.Move(1, 1))
        model.on(Event.Copied(true))
        model.on(Event.Copied(true))
        assertEquals(listOf(1), pressed)
        assertNull(model.notice)

        // The person has clicked somewhere else in the meantime.
        val second = picture(2)
        model.give(second, ByteArray(7))
        model.send(Input.Press(Button.Left, true))
        model.on(Event.Copied(true))
        assertEquals(R.string.notice_picture_there, model.notice)

        // Only the one that was chosen last counts.
        val third = picture(3)
        val fourth = picture(4)
        engine.calls.clear()
        model.give(third, ByteArray(3))
        model.give(fourth, ByteArray(4))
        assertEquals(listOf("copied 4"), engine.calls)
        model.on(Event.Copied(false))
        assertEquals(R.string.notice_picture_failed, model.notice)
        assertEquals(listOf(1), pressed)

        // It cannot be read.
        model.give(picture(5), null)
        assertEquals(R.string.notice_picture_failed, model.notice)

        // Text is newer than the picture that is still on its way.
        val sixth = picture(6)
        model.give(sixth, ByteArray(6))
        engine.calls.clear()
        assertTrue(model.giveClipboard("text"))
        assertEquals("copied null", engine.calls.first())
        model.on(Event.Copied(true))

        // The connection is lost meanwhile.
        val last = picture(7)
        model.give(last, ByteArray(7))
        link(LinkState.Reconnecting)
        assertEquals(R.string.notice_picture_failed, model.notice)
        link(LinkState.Connected)
        model.on(Event.Copied(true))
        assertEquals(listOf(1), pressed)
    }

    @Test
    fun nothingIsSharedWhileOneSideDoesNotWantIt() {
        assertFalse("nobody is there yet", engine.shares)
        model.back()
        assertTrue(engine.shares)
        connected()
        model.on(Event.Displays(emptyList(), 1, copied = false))
        assertEquals(R.string.notice_picture_old, model.apart(picture = true))
        assertNull(model.apart(picture = false))
        model.on(Event.Share(false))
        assertEquals(R.string.notice_apart, model.apart(picture = false))
        link(LinkState.Reconnecting)
        link(LinkState.Connected)
        assertNull("the PC says it again if it is still so", model.apart(picture = false))

        model.shares(false)
        assertFalse(engine.shares)
        assertEquals(R.string.notice_apart_here, model.apart(picture = false))
        model.on(Event.Clipboard("secret"))
        assertEquals(emptyList<String>(), copied)
        assertFalse("it is the same after a restart", Choices(saved).clipboard)
        model.putBack()
        assertTrue(engine.shares)
        model.away()
        assertFalse("a large picture does not come while nobody is there", engine.shares)
    }

    @Test
    fun textThatIsTooLongIsNotSent() {
        assertTrue(model.giveClipboard("ş".repeat(MAX_CLIPBOARD / 2)))
        engine.calls.clear()
        assertFalse(model.giveClipboard("ş".repeat(MAX_CLIPBOARD / 2 + 1)))
        assertEquals(emptyList<String>(), engine.calls)
    }

    @Test
    fun onlyAConnectionThatStaysSlowIsCalledSlow() {
        val remote = Remote("a", "Office")
        for (ms in listOf(40, 900, 40, 50, 30)) remote.measured(ms)
        assertEquals(Speed.Good, remote.speed)
        repeat(3) { remote.measured(300) }
        assertEquals(Speed.Slow, remote.speed)
        repeat(5) { remote.measured(Int.MAX_VALUE) }
        assertEquals(Speed.VerySlow, remote.speed)
        remote.forgetTimes()
        assertEquals(Speed.Good, remote.speed)
    }

    @Test
    fun thePageSaysWhyThePcCannotBeUsed() {
        model.connect("a")
        val remote = model.remote!!
        link(LinkState.Connecting)
        link(LinkState.Connected)
        assertEquals("there is no picture yet", R.string.connecting, sentence(remote))
        assertFalse(remote.usable)
        model.on(Event.Picture(1920, 1080))
        assertTrue(remote.usable)
        for ((state, words) in listOf(ScreenState.Locked to R.string.locked, ScreenState.Off to R.string.no_screen)) {
            model.on(Event.Screen(state))
            assertEquals(words, sentence(remote))
            assertFalse(remote.usable)
        }
        model.on(Event.Screen(ScreenState.Shown))
        for ((all, words) in listOf(false to R.string.notice_admin, true to R.string.notice_admin_all)) {
            model.on(Event.Admin(all))
            assertEquals(words, model.notice)
            assertTrue("everything else works", remote.usable)
        }
        link(LinkState.Reconnecting)
        assertEquals(R.string.reconnecting, sentence(remote))
        assertFalse(remote.usable)
        link(LinkState.Connected)
        assertTrue("the last picture is still there", remote.usable)
    }

    @Test
    fun aPhoneWithoutANetworkDoesNotBlameThePc() {
        for ((online, why) in listOf(true to Why.Unreachable, false to Why.NoInternet)) {
            model.network(online)
            model.connect("a")
            link(LinkState.Connecting)
            link(LinkState.Ended, Why.Unreachable)
            assertEquals(why, model.remote?.why)
        }
    }

    /** While the phone had no network every PC was silent. That says nothing about the PC. */
    @Test
    fun aSilenceWithoutANetworkIsNotHeldAgainstThePc() {
        val laptop = Device("b", "Laptop", true, null, Here.No, null, 90)
        val home = Device("c", "Home", true, null, Here.Off)
        fun said() = model.account.devices.map { status(it, model.online, internet(model.online, model.account))?.mark }
        model.on(signedIn.copy(devices = listOf(office, laptop, home)))
        assertEquals(listOf(Mark.Offline, Mark.Offline, Mark.Off), said())
        model.network(false)
        assertEquals("only what is known from before", listOf(null, Mark.Old, null), said())
        model.on(signedIn.copy(devices = listOf(office, laptop, home.copy(here = Here.No))))
        assertEquals("the engine has asked in the meantime", listOf(null, Mark.Old, null), said())
        model.network(true)
        assertEquals("nobody has asked again yet", listOf(Mark.Unknown, Mark.Old, Mark.Unknown), said())
        model.on(signedIn.copy(devices = listOf(office, laptop.copy(here = Here.Yes), home.copy(here = Here.Off))))
        assertEquals(listOf(Mark.Offline, Mark.Online, Mark.Off), said())
        model.network(true)
        assertEquals("the same network changes nothing", listOf(Mark.Offline, Mark.Online, Mark.Off), said())
    }

    @Test
    fun aBreakDoesNotLeaveThePageOfThePc() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        val remote = model.remote!!
        val picture = Event.Picture(1920, 1200)
        model.on(picture)
        assertTrue(remote.usable)
        repeat(3) {
            link(LinkState.Reconnecting)
            assertFalse("a tap would be for a picture that is old", remote.usable)
            assertSame("the last picture stays", picture, remote.picture)
            link(LinkState.Connected)
            assertTrue(remote.usable)
        }
        link(LinkState.Reconnecting)
        link(LinkState.Ended, Why.Unreachable)
        assertEquals("the person decides what happens then", Page.Remote, model.page)
        assertSame(remote, model.remote)
    }

    @Test
    fun whoComesBackSeesTheSameScreenAgain() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        model.on(Event.Displays(listOf(Display(1, "One", 1920, 1080), Display(2, "Two", 1920, 1080)), 2))
        engine.calls.clear()
        model.away()
        model.back()
        assertEquals(listOf(Say.pause(true), Say.pause(false)), engine.calls)
        // Android has stopped the app for a while.
        link(LinkState.Reconnecting)
        link(LinkState.Ended, Why.NoInternet)
        engine.calls.clear()
        model.back()
        assertEquals(listOf("connect a 2712 2712 120 true", Say.fields(true), Say.display(2)), engine.calls)
        link(LinkState.Connecting)
        link(LinkState.Ended, Why.Removed)
        engine.calls.clear()
        model.back()
        assertEquals("the person has to do something first", emptyList<String>(), engine.calls)
    }
}
