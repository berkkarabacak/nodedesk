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

private class FakeEngine(private val account: String) : Engine {
    val calls = mutableListOf<String>()
    override fun start(
        context: Context, folder: String, deviceName: String, machine: String, tokens: Tokens, shelf: Shelf, google: String?,
    ) {}
    override fun listen(listener: Listener?) {}
    override fun account() = account
    override fun signIn() = call("signIn")
    override fun signOut() = call("signOut")
    override fun look(yes: Boolean) = call("look $yes")
    override fun rename(id: String, name: String) = call("rename $id $name")
    override fun remove(id: String) = call("remove $id")
    override fun cancelChange() = call("cancelChange")
    override fun connect(id: String, width: Int, height: Int, fps: Int, sound: Boolean) =
        call("connect $id $width $height $fps $sound")
    override fun surface(surface: Surface?) {}
    override fun send(message: String) = call(message)
    override fun sendFiles(names: Array<String>, sizes: LongArray, files: IntArray) =
        call("sendFiles ${names.toList()} ${sizes.toList()} ${files.toList()}")
    override fun saveFiles(offer: Int) = call("saveFiles $offer")
    override fun cancelFiles(job: String) = call("cancelFiles $job")
    override fun microphone(on: Boolean) = call("microphone $on")
    override fun disconnect() = call("disconnect")
    override fun networkChanged(other: Boolean) {}
    private fun call(what: String) { calls += what }
}

private class FakeGoogle : SignIn {
    /** The one who waits for an answer. */
    var waits: ((Answer) -> Unit)? = null
    lateinit var closed: Answer
    override fun ask(answer: (Answer) -> Unit) { waits = answer }
    override fun read(result: ActivityResult) = closed
    override fun token(email: String?, refused: String?) = null
}

private class FakePreferences : SharedPreferences, SharedPreferences.Editor {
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
    private val model = Model(engine, google, Choices(saved), { Glass(2712, 120) }, copied::add, true)
    private fun link(state: LinkState, why: Why? = null) = model.on(Event.Link(state, why))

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
        val old = Model(engine, google, Choices(saved), { Glass(2712, 120) }, copied::add, false)
        old.connect("a")
        old.on(Event.Link(LinkState.Connecting, null))
        old.on(Event.Offer(1, listOf(Listed("a.txt", 5)), folders = true, more = false))
        assertNull(old.remote!!.offer)
    }

    @Test
    fun whatTheEngineRemembersIsThereAtOnce() = assertEquals(signedIn, model.account)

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
            "true" to { model.back() }, "" to { model.on(signedIn) }, "false" to { model.open(Page.About) }, "true" to { model.open(Page.Home) },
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
    fun theMicrophoneIsOnOnlyWhileThePersonWantsItAndSeesThePc() {
        fun usable(microphone: Boolean = true) {
            link(LinkState.Connecting)
            link(LinkState.Connected)
            model.on(Event.Displays(emptyList(), 1, true, microphone))
            model.on(Event.Picture(1920, 1080))
            engine.calls.clear()
        }
        fun mic() = model.remote?.mic
        fun turnOn() {
            model.microphone(true)
            model.on(Event.Microphone(true))
            assertEquals(Mic.On, mic())
            assertEquals(listOf("microphone true"), engine.calls)
            assertEquals(R.string.notice_microphone_on, model.notice)
            engine.calls.clear()
        }
        model.on(signedIn)
        model.microphone(true)
        model.connect("a")
        model.microphone(true)
        usable(microphone = false)
        model.microphone(true)
        assertEquals("this PC cannot", Mic.Off, mic())
        assertEquals(emptyList<String>(), engine.calls)
        assertNull(model.notice)

        usable()
        model.microphone(true)
        model.microphone(true)
        assertEquals("the PC has not said yet that it listens", Mic.Starting, mic())
        assertNull(model.notice)
        model.on(Event.Microphone(true))
        assertEquals(listOf("microphone true"), engine.calls)
        model.microphone(false)
        assertEquals(R.string.notice_microphone_off, model.notice)
        assertEquals(listOf("microphone true", "microphone false"), engine.calls)
        model.on(Event.Microphone(true))
        assertEquals("that was about the time before", Mic.Off, mic())
        engine.calls.clear()

        turnOn()
        model.on(Event.Microphone(false))
        assertEquals(Mic.Off, mic())
        assertEquals(R.string.notice_microphone_failed, model.notice)
        assertEquals(listOf("microphone false"), engine.calls)
        engine.calls.clear()

        turnOn()
        model.away()
        assertEquals(Mic.Off, mic())
        assertEquals(listOf("microphone false", Say.pause(true)), engine.calls.filter { !it.startsWith("look") })
        model.back()
        assertEquals("it does not come back by itself", Mic.Off, mic())
        engine.calls.clear()

        turnOn()
        model.listen()
        assertEquals("this is for the phone alone", listOf("microphone false", Say.sound(false)), engine.calls)
        engine.calls.clear()

        turnOn()
        link(LinkState.Reconnecting)
        assertEquals(Mic.Off, mic())
        assertEquals(listOf("microphone false"), engine.calls)

        usable()
        turnOn()
        model.leave()
        assertEquals("microphone false", engine.calls.first())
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
        Model(engine, google, Choices(saved), { Glass(100, 60) }, {}, true).connect("a")
        assertEquals("connect a 100 100 60 false", engine.calls[0])
        assertTrue(engine.calls[1].contains("saver"))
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
        assertEquals(listOf("connect a 2712 2712 120 true", Say.display(2)), engine.calls)
        link(LinkState.Connecting)
        link(LinkState.Ended, Why.Removed)
        engine.calls.clear()
        model.back()
        assertEquals("the person has to do something first", emptyList<String>(), engine.calls)
    }
}
