package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MicrophoneTest {
    /** A PC that can hear, a person who sees its page, and Android has said yes. */
    private val good = Ear(
        Hears.ByItself, wanted = true, held = false, allowed = Allowed.Yes, can = true, linked = true, usable = true, seen = true, ready = true,
        dictation = false, on = false, failures = 0, rests = false,
    )
    private val held = good.copy(hears = Hears.Held, wanted = false, held = true)
    private val on = good.copy(on = true)

    @Test
    fun theRulesOfTheMicrophone() {
        val table = listOf(
            Triple("it just works", good, Next.On),
            Triple("it stays on", on, Next.On),
            Triple("the person has turned it off", good.copy(wanted = false), Next.Off),
            Triple("and while it is on", on.copy(wanted = false), Next.Off),
            Triple("only when I turn it on: nobody has", good.copy(hears = Hears.Switched, wanted = false), Next.Off),
            Triple("only when I turn it on: I have", good.copy(hears = Hears.Switched), Next.On),
            Triple("a finger holds the button", held, Next.On),
            Triple("it was lifted", held.copy(held = false, on = true), Next.Off),
            Triple("holding wins over everything that was wanted before", held.copy(held = false, wanted = true), Next.Off),
            // The permission of Android.
            Triple("nobody has been asked yet", good.copy(allowed = Allowed.Open), Next.Ask),
            Triple("not before the help is closed", good.copy(allowed = Allowed.Open, ready = false), Next.Off),
            Triple("not without a picture", good.copy(allowed = Allowed.Open, usable = false), Next.Off),
            Triple("nobody asks for a PC that cannot hear", good.copy(allowed = Allowed.Open, can = false), Next.Off),
            Triple("nobody asks whoever does not want it", good.copy(allowed = Allowed.Open, wanted = false), Next.Off),
            Triple("the button asks by itself", good.copy(allowed = Allowed.Open, hears = Hears.Switched), Next.Off),
            Triple("and so does a finger that holds it", held.copy(allowed = Allowed.Open), Next.Off),
            Triple("whoever said no is not asked again", good.copy(allowed = Allowed.No), Next.Off),
            Triple("Android has taken it back", on.copy(allowed = Allowed.No), Next.Off),
            Triple("not by holding either", held.copy(allowed = Allowed.No), Next.Off),
            // The PC and the connection.
            Triple("this PC cannot hear", good.copy(can = false), Next.Off),
            Triple("it cannot any more", on.copy(can = false), Next.Off),
            Triple("the connection is being repaired", on.copy(linked = false, usable = false), Next.Off),
            Triple("not before the first picture", good.copy(usable = false), Next.Off),
            Triple("a PC that is locked still hears, like a laptop", on.copy(usable = false), Next.On),
            Triple("not under the help", good.copy(ready = false), Next.Off),
            // The person.
            Triple("nobody sees the page", on.copy(seen = false), Next.Off),
            Triple("nobody sees it, but a finger seems to be there", held.copy(seen = false, on = true), Next.Off),
            Triple("the person speaks to the phone itself", on.copy(dictation = true), Next.Off),
            Triple("also while holding", held.copy(dictation = true), Next.Off),
            // Failures.
            Triple("it has just failed", good.copy(failures = 1, rests = true), Next.Off),
            Triple("one more try", good.copy(failures = 1), Next.On),
            Triple("then only the person tries again", good.copy(failures = TRIES), Next.Off),
        )
        for ((why, ear, next) in table) assertEquals(why, next, next(ear))
    }

    /** Whatever comes together: nobody is heard without the permission, the page, the PC and the wish for it. */
    @Test
    fun nobodyIsHeardByAccident() {
        val both = listOf(false, true)
        var heard = 0
        for (hears in Hears.entries) for (allowed in Allowed.entries) for (failures in 0..TRIES) for (bits in 0 until 1024) {
            fun bit(n: Int) = both[bits shr n and 1]
            val ear = Ear(hears, bit(0), bit(1), allowed, bit(2), bit(3), bit(4), bit(5), bit(6), bit(7), bit(8), failures, bit(9))
            val next = next(ear)
            if (next == Next.Off) continue
            heard++
            assertTrue("$ear", ear.can && ear.linked && ear.seen && !ear.dictation && failures < TRIES)
            assertTrue("$ear", if (hears == Hears.Held) ear.held else ear.wanted)
            assertEquals("$ear", if (next == Next.On) Allowed.Yes else Allowed.Open, allowed)
        }
        assertTrue(heard > 0)
    }

    private val engine = FakeEngine(
        """{"e":"account","state":"in","email":"ann@example.com","problem":null,"name":"Phone",""" +
            """"devices":[{"id":"a","name":"Office","platform":"windows","used":null,"here":"no"}]}""",
    )
    private val saved = FakePreferences()
    private var allowed = true
    private fun model() = Model(engine, FakeGoogle(), Choices(saved), { Glass(2712, 120) }, {}, true) { allowed }.apply { back() }
    private val model = model()
    private val remote get() = model.remote!!

    private fun link(state: LinkState, why: Why? = null) = model.on(Event.Link(state, why))

    /** The PC answers, and the page of it is there. */
    private fun answers(model: Model = this.model, can: Boolean? = true) {
        model.on(Event.Link(LinkState.Connecting, null))
        model.on(Event.Link(LinkState.Connected, null))
        model.on(Event.Displays(emptyList(), 1, true, can))
        model.on(Event.Picture(1920, 1080))
        model.ready()
    }

    private fun connect() {
        model.connect("a")
        answers()
    }

    /** What the engine was told about the microphone since the last time. */
    private fun told() = engine.calls.filter { it.startsWith("microphone") }.map { it == "microphone true" }.also { engine.calls.clear() }

    /** The engine has turned it on, and the PC says that it hears it. */
    private fun works() {
        assertEquals(listOf(true), told())
        assertEquals(Mic.Starting, remote.mic)
        model.on(Event.Microphone(true))
        assertEquals(Mic.On, remote.mic)
    }

    @Test
    fun theMicrophoneIsOnByItself() {
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        model.on(Event.Displays(emptyList(), 1, true, true))
        model.on(Event.Picture(1920, 1080))
        assertEquals("the help may come first", emptyList<Boolean>(), told())
        model.ready()
        works()
        assertTrue("the sign has words the first time", remote.words)
        assertNull("nothing else is said", model.notice)
        remote.words = false // Four seconds later.
        model.on(Event.Screen(ScreenState.Locked))
        model.on(Event.Screen(ScreenState.Shown))
        assertEquals("the lock screen of the PC changes nothing", emptyList<Boolean>(), told())
        model.leave()
        assertEquals(listOf(false), told())
        connect()
        works()
        assertTrue("another connection begins with words again", remote.words)
    }

    @Test
    fun itComesBackWithoutAWord() {
        connect()
        works()
        remote.words = false
        fun back(why: String) {
            assertEquals(why, Mic.On, remote.mic.also { assertFalse(why, remote.words) })
            assertNull(why, model.notice)
        }
        // The app was left, or the phone was locked.
        model.away()
        assertEquals("the PC is told first that nobody is there", listOf("microphone false", Say.pause(true)), engine.calls)
        assertEquals(Mic.Off, remote.mic)
        engine.calls.clear()
        model.back()
        assertEquals("the engine takes it only after that", listOf(Say.pause(false), "microphone true"), engine.calls)
        works()
        back("after the app was left")
        // A short break.
        link(LinkState.Reconnecting)
        assertEquals(listOf(false), told())
        link(LinkState.Connected)
        assertEquals("the PC has not said yet that it can", emptyList<Boolean>(), told())
        model.on(Event.Displays(emptyList(), 1, true, true))
        works()
        back("after a break")
        // Android stopped the app for a while, and the connection with it.
        model.away()
        link(LinkState.Ended, Why.NoInternet)
        engine.calls.clear()
        model.back()
        answers()
        works()
        back("after the connection was made anew")
        model.connect("a")
        answers()
        assertFalse("also when the person has tried again", remote.words)
    }

    @Test
    fun whatThePersonSaidLastStays() {
        connect()
        works()
        model.microphone(false)
        assertEquals(listOf(false), told())
        assertEquals("this is about whom the PC hears now", R.string.notice_microphone_off, model.notice)
        model.on(Event.Microphone(true))
        assertEquals("that was about the time before", Mic.Off, remote.mic)
        model.away()
        model.back()
        model.leave()
        connect()
        assertEquals("not in the next connection either", emptyList<Boolean>(), told())
        assertFalse("not after a restart", Choices(saved).microphone)
        model.microphone(true)
        works()
        model.leave()
        told()
        connect()
        works()
    }

    @Test
    fun onlyWhenITurnItOnMeansOneConnection() {
        model.hears(Hears.Switched)
        connect()
        assertEquals(emptyList<Boolean>(), told())
        model.microphone(true)
        works()
        model.away()
        told()
        model.back()
        works()
        link(LinkState.Ended, Why.Unreachable)
        told()
        model.back()
        answers()
        works()
        model.leave()
        told()
        connect()
        assertEquals("the next one begins without it", emptyList<Boolean>(), told())
        model.microphone(true)
        works()
        model.hears(Hears.Switched)
        assertEquals("whoever chooses this wants it off now", listOf(false), told())
        model.hears(Hears.ByItself)
        works()
    }

    @Test
    fun aMicrophoneThatIsHeldEndsWithTheFinger() {
        connect()
        works()
        model.hears(Hears.Held)
        assertEquals("holding wins", listOf(false), told())
        model.microphone(true)
        assertEquals("a gesture cannot hold it", R.string.notice_microphone_hold, model.notice)
        model.notice = null
        remote.told = false
        model.hold(true)
        works()
        assertFalse("whoever holds it knows", remote.words)
        model.microphone(true) // Android says that it is allowed.
        model.hold(false)
        assertEquals(listOf(false), told())
        assertNull(model.notice)
        // Android asked first, and meanwhile the finger was lifted.
        allowed = false
        model.hold(true)
        model.hold(false)
        allowed = true
        model.microphone(true)
        assertEquals(emptyList<Boolean>(), told())
        assertEquals(R.string.notice_microphone_hold, model.notice)
        assertFalse(model.switchMicrophone())
        // The setting changes while it is on.
        model.hold(true)
        works()
        model.hears(Hears.Switched)
        assertEquals(listOf(false), told())
    }

    @Test
    fun theQuestionComesOnceAndAfterTheHelp() {
        allowed = false
        model.connect("a")
        link(LinkState.Connecting)
        link(LinkState.Connected)
        model.on(Event.Displays(emptyList(), 1, true, true))
        model.on(Event.Picture(1920, 1080))
        assertFalse("the help is open", model.asksToHear)
        model.ready()
        assertTrue(model.asksToHear)
        link(LinkState.Reconnecting)
        assertFalse(model.asksToHear)
        answers()
        assertTrue("nobody has answered it", model.asksToHear)
        model.toldWhatHears(true)
        assertFalse("now Android asks", model.asksToHear)
        assertEquals(emptyList<Boolean>(), told())
        allowed = true
        model.microphone(true)
        works()
    }

    @Test
    fun whoSaysNoIsNotAskedAgain() {
        allowed = false
        connect()
        model.toldWhatHears(true)
        model.microphoneRefused()
        assertEquals("it says how to allow it", R.string.notice_microphone_refused, model.notice)
        model.leave()
        connect()
        assertFalse(model.asksToHear)
        val restarted = model()
        restarted.connect("a")
        answers(restarted)
        assertFalse(restarted.asksToHear)
        restarted.putBack()
        assertFalse("nor because all settings were put back", restarted.asksToHear)
        assertEquals(emptyList<Boolean>(), told())
        // The person has changed the mind in the settings of Android.
        allowed = true
        model.away()
        model.back()
        works()
    }

    @Test
    fun notNowMeansOff() {
        allowed = false
        connect()
        model.toldWhatHears(false)
        assertFalse(model.asksToHear)
        assertFalse(model.choices.microphone)
        allowed = true
        model.leave()
        connect()
        assertEquals("the permission alone does not turn it on", emptyList<Boolean>(), told())
        model.microphone(true) // The button.
        works()
        assertTrue(Choices(saved).microphone)
    }

    @Test
    fun aRefusalAtTheButtonCountsToo() {
        allowed = false
        model.hears(Hears.Switched)
        connect()
        assertFalse(model.asksToHear)
        model.microphoneRefused()
        model.hears(Hears.ByItself)
        assertFalse(model.asksToHear)
    }

    /** The settings are also there while no PC is shown. */
    @Test
    fun theSettingsLetAndroidAsk() {
        allowed = false
        assertTrue("on by itself needs a yes to Android", model.hears(Hears.ByItself))
        assertFalse("the button asks when it is used", model.hears(Hears.Switched) || model.hears(Hears.Held))
        assertTrue(model.hears(Hears.ByItself))
        model.androidAsks()
        model.microphoneRefused()
        assertTrue("the settings say so and lead to those of Android", Choices(saved).refused)
        // The person has allowed it there and comes back.
        allowed = true
        model.away()
        model.back()
        assertFalse(model.choices.refused)
        assertFalse("nothing is left to ask", model.hears(Hears.ByItself))
        // Android asks from the settings while a PC is behind them.
        allowed = false
        connect()
        model.toldWhatHears(false)
        assertTrue("Turn the microphone on again", model.hears(Hears.ByItself))
        model.androidAsks()
        assertFalse("two questions at once would be too much", model.asksToHear)
        assertEquals(emptyList<Boolean>(), told())
        allowed = true
        model.microphone(true)
        works()
    }

    @Test
    fun aPermissionForOnlyThisTimeIsNoNoForEver() {
        allowed = false
        connect()
        model.toldWhatHears(true)
        allowed = true
        model.microphone(true)
        works()
        // Android takes it back and ends the app.
        allowed = false
        val next = model()
        next.connect("a")
        answers(next)
        assertTrue("it asks again instead of being off without a word", next.asksToHear)
        next.toldWhatHears(true)
        next.microphoneRefused()
        val last = model()
        last.connect("a")
        answers(last)
        assertFalse("now it was a no", last.asksToHear)
    }

    @Test
    fun aQuestionWithoutAnAnswerComesAgain() {
        allowed = false
        connect()
        model.toldWhatHears(true)
        model.on(Event.Picture(1280, 720))
        assertFalse("Android asks at the moment", model.asksToHear)
        // The app is swiped away meanwhile.
        val next = model()
        next.connect("a")
        answers(next)
        assertTrue(next.asksToHear)
    }

    @Test
    fun whoeverTurnedItOffIsNotHeardBecauseTheSettingsWerePutBack() {
        connect()
        works()
        model.microphone(false)
        told()
        model.putBack()
        assertEquals(emptyList<Boolean>(), told())
        assertFalse("not after a restart either", Choices(saved).microphone)
        model.leave()
        // Here nobody has said that it should be off, and at first it is on by itself.
        model.hears(Hears.Switched)
        connect()
        assertEquals(emptyList<Boolean>(), told())
        remote.told = true // It was on before in this connection.
        model.putBack()
        works()
        assertTrue("nobody has asked for that, so it is said in words", remote.words)
        remote.words = false
        model.putBack()
        assertEquals("it was on already", emptyList<Boolean>(), told())
        assertFalse(remote.words)
    }

    @Test
    fun aPcThatCanLearnToHearSaysSoOnceWithTheButton() {
        val could = Event.Displays(emptyList(), 1, files = true, microphone = false, check = true, cable = true)
        fun meet(pc: String) {
            model.connect(pc)
            link(LinkState.Connecting)
            link(LinkState.Connected)
            model.on(could)
            model.on(Event.Picture(1920, 1080))
        }
        meet("a")
        assertNull("the help may come first", model.notice)
        model.ready()
        assertEquals(R.string.notice_hear, model.notice)
        engine.calls.clear()
        model.letHear()
        assertNull(model.notice)
        assertTrue("the card shows how far it is", remote.checking)
        assertEquals("one tap is enough", listOf(Say.check(true), Say.cable()), engine.calls)
        model.letHear()
        assertEquals("not twice", 1, engine.calls.count { it == Say.cable() })
        model.on(Event.Cabling(Cable.Ready))
        assertEquals("and the voice goes there at once", Mic.Starting, remote.mic)
        model.leave()
        meet("a")
        model.ready()
        assertNull("the person knows it already", model.notice)
        assertFalse(model.switchMicrophone())
        assertEquals("but whoever wants to be heard gets the button again", R.string.notice_hear, model.notice)
        model.leave()
        model.notice = null
        model.choices.microphone = false
        meet("a2")
        model.ready()
        assertNull("nobody wants to be heard", model.notice)
    }

    @Test
    fun aGestureMeansNothingForAPcThatCannotHear() {
        connect()
        works()
        assertFalse(model.switchMicrophone())
        assertEquals("off", listOf(false), told())
        model.leave()
        allowed = false
        model.connect("a")
        answers(can = false)
        assertFalse("Android does not ask for nothing", model.switchMicrophone())
        assertEquals("the person hears why", R.string.notice_microphone_missing, model.notice)
        assertFalse("it stays off for the others", Choices(saved).microphone)
        link(LinkState.Reconnecting)
        model.notice = null
        assertFalse(model.switchMicrophone())
        assertNull("nobody knows it at the moment", model.notice)
        answers()
        assertTrue("this one can", model.switchMicrophone())
    }

    @Test
    fun wordsThatNobodyCouldReadComeAgain() {
        connect()
        works()
        assertTrue(remote.words)
        model.on(Event.Microphone(false))
        assertFalse(remote.words)
        told()
        model.rested()
        works()
        assertTrue("now it really is on", remote.words)
        remote.words = false // Four seconds later.
        model.on(Event.Microphone(false))
        model.rested()
        told()
        assertFalse("once is enough", remote.words)
    }

    /** For one connection means: until somebody ends it. */
    @Test
    fun aConnectionThatWasEndedIsOver() {
        model.hears(Hears.Switched)
        for (why in Why.entries - Why.Closed) {
            connect()
            model.microphone(true)
            works()
            remote.words = false
            link(LinkState.Ended, why)
            told()
            model.connect("a") // Try again, any time later.
            answers()
            val lost = why == Why.Unreachable || why == Why.NoInternet
            assertEquals("$why", if (lost) listOf(true) else emptyList(), told())
            assertFalse("$why", remote.words)
            model.microphone(true)
            assertEquals("$why: another connection begins with words", !lost, remote.words)
            model.leave()
            told()
        }
    }

    @Test
    fun aFailureIsTriedOnceMoreAndNotForEver() {
        connect()
        works()
        model.on(Event.Microphone(false))
        assertEquals(listOf(false), told())
        assertNull("perhaps it works in a moment", model.notice)
        assertTrue(remote.rests)
        model.on(Event.Picture(1280, 720))
        assertEquals("not at once", emptyList<Boolean>(), told())
        model.rested()
        works()
        model.on(Event.Microphone(false))
        assertEquals(R.string.notice_microphone_failed, model.notice)
        assertEquals(listOf(false), told())
        assertFalse(remote.rests)
        model.notice = null
        // Nothing of this may begin it again.
        model.rested()
        model.on(Event.Screen(ScreenState.Locked))
        model.on(Event.Screen(ScreenState.Shown))
        model.on(Event.Picture(1920, 1080))
        model.on(Event.Microphone(false))
        assertEquals(emptyList<Boolean>(), told())
        assertNull(model.notice)
        // Any of these may help: the person tries it or comes back, the link is a new one, or it is another connection.
        val helps = listOf(
            { model.microphone(true) },
            { model.away(); model.back() },
            { link(LinkState.Reconnecting); answers() },
            { model.leave(); connect() },
        )
        for ((n, help) in helps.withIndex()) {
            help()
            assertEquals("$n", true, told().last())
            model.on(Event.Microphone(false))
            assertTrue("$n: perhaps that was about the time before", remote.rests)
            assertNull("$n", model.notice)
            model.rested()
            model.on(Event.Microphone(false))
            assertEquals("$n", R.string.notice_microphone_failed, model.notice)
            assertEquals("$n", Mic.Off, remote.mic)
            model.notice = null
            told()
        }
    }

    @Test
    fun aFailureLongAgoDoesNotCount() {
        connect()
        works()
        model.on(Event.Microphone(false))
        model.rested()
        told()
        model.on(Event.Microphone(true))
        model.lasted() // A minute later.
        model.on(Event.Microphone(false))
        assertNull("this is not the second time", model.notice)
        assertTrue(remote.rests)
        model.rested()
        assertEquals(Mic.Starting, remote.mic)
    }

    @Test
    fun aLateWordAboutTheVoiceBeforeDoesNotEndTheNewOne() {
        connect()
        works()
        model.microphone(false)
        model.notice = null
        model.microphone(true)
        model.on(Event.Microphone(false))
        assertNull(model.notice)
        model.rested()
        assertEquals(Mic.Starting, remote.mic)
    }

    @Test
    fun whoSpeaksToThePhoneIsNotHeardByThePc() {
        connect()
        works()
        model.listen()
        assertEquals("this is for the phone alone", listOf("microphone false", Say.sound(false)), engine.calls)
        engine.calls.clear()
        // The page for speaking covers this one for a while.
        model.away()
        model.back()
        assertEquals("the person still speaks", emptyList<Boolean>(), told())
        model.heard("open the mail")
        assertEquals(listOf(Say.sound(true), "microphone true"), engine.calls)
        works()
        model.microphone(false)
        told()
        model.listen()
        model.heard(null)
        assertEquals("it was off before", emptyList<Boolean>(), told())
    }

    // Speak to type

    private class Said : Ears {
        override var there = true
        var hearing: Hearing? = null
        override fun begin(language: String?, hearing: Hearing) { this.hearing = hearing.also { it.ready() } }
        override fun finish() { hearing?.over(null) }
        override fun drop() { hearing = null }
    }

    private val said = Said()
    private val typed = mutableListOf<String>()

    /** The same phone, but it can turn speech into text. */
    private fun speaks(can: Boolean?): Model {
        val clock = FakeClock()
        val model = Model(engine, FakeGoogle(), Choices(saved), { Glass(2712, 120) }, {}, true, talk = Talk(said, clock)) { allowed }.apply { back() }
        model.talk.type = { typed += it }
        fun on(event: Event) = model.on(event)
        model.connect("a")
        on(Event.Link(LinkState.Connecting, null))
        on(Event.Link(LinkState.Connected, null))
        on(Event.Displays(emptyList(), 1, true, can))
        on(Event.Picture(1920, 1080))
        model.ready()
        engine.calls.clear()
        return model
    }

    @Test
    fun whatIsSaidIsTypedAndThePcDoesNotHearItToo() {
        val model = speaks(can = true)
        model.on(Event.Microphone(true))
        assertFalse(model.switchTalk("en-US"))
        assertTrue(model.talk.on)
        assertEquals("not twice, and not with its sound in between", listOf("microphone false", Say.sound(false)), engine.calls)
        engine.calls.clear()
        said.hearing!!.certain("Good morning.")
        assertEquals(listOf("Good morning. "), typed)
        model.switchTalk("en-US")
        assertFalse(model.talk.on)
        assertEquals(listOf(Say.sound(true), "microphone true"), engine.calls)
        assertNull(model.notice)
    }

    @Test
    fun aPcWithoutAVirtualMicrophoneIsNoReason() {
        val model = speaks(can = false)
        model.switchTalk(null)
        said.hearing!!.certain("It works")
        assertEquals(listOf("It works "), typed)
        said.hearing!!.over(Deaf.Refused)
        assertFalse(model.talk.on)
        assertEquals(R.string.notice_talk_refused, model.notice)
        said.there = false
        model.switchTalk(null)
        assertEquals(R.string.notice_no_speech, model.notice)
    }

    @Test
    fun nobodyIsHeardWithoutSeeingIt() {
        for (end in listOf<(Model) -> Unit>({ it.away() }, { it.leave() }, { it.on(Event.Link(LinkState.Reconnecting, null)) }, { it.on(Event.Screen(ScreenState.Off)) })) {
            val model = speaks(can = false)
            model.switchTalk(null)
            said.hearing!!.partly("a secret")
            end(model)
            assertFalse(model.talk.on)
            assertNull("the phone does not listen any more", said.hearing)
            assertTrue(typed.isEmpty())
            model.leave()
        }
    }

    @Test
    fun androidAsksBeforeAnybodySpeaks() {
        allowed = false
        val model = speaks(can = true)
        model.toldWhatHears(false)
        assertTrue("Android asks now", model.switchTalk("tr-TR"))
        assertFalse(model.talk.on)
        model.microphoneRefused()
        assertFalse(model.talk.on)
        assertTrue(model.switchTalk("tr-TR"))
        allowed = true
        model.mayHearNow()
        assertTrue("the person need not tap again", model.talk.on)
    }

    // The sound check

    @Test
    fun thePcMeasuresOnlyWhileTheCardIsOpen() {
        connect()
        engine.calls.clear()
        model.check(true)
        assertTrue(remote.checking)
        assertEquals("an older PC does not know it", emptyList<String>(), engine.calls)
        model.on(Event.Displays(emptyList(), 1, true, true, check = true))
        assertEquals(listOf(Say.check(true)), engine.calls.filter { "check" in it })
        engine.calls.clear()
        model.on(Event.Devices("Desk", "Cable"))
        model.on(Event.Levels(3, 70))
        assertEquals("Cable", remote.used!!.microphone)
        assertEquals(70, remote.levels.microphone)
        model.away()
        engine.calls.clear()
        model.back()
        assertTrue("it has stopped meanwhile", engine.calls.indexOf(Say.check(true)) > engine.calls.indexOf(Say.pause(false)))
        engine.calls.clear()
        model.check(false)
        model.check(false)
        assertEquals(listOf(Say.check(false)), engine.calls.filter { "check" in it })
        assertEquals(0, remote.levels.microphone)
    }

    @Test
    fun aPcThatCannotHearIsNeverAsked() {
        allowed = false
        for (can in listOf(false, null)) {
            model.connect("a")
            answers(can = can)
            model.microphone(true)
            assertFalse(model.asksToHear)
            allowed = true
            model.ready()
            assertEquals("$can", emptyList<Boolean>(), told())
            assertNull(model.notice)
        }
    }

    @Test
    fun olderSettingsStillCount() {
        saved.map.clear()
        assertEquals(Hears.ByItself, Choices(saved).hears)
        saved.map += "microphoneHeld" to true
        val choices = Choices(saved)
        assertEquals(Hears.Held, choices.hears)
        assertEquals("after a restart", Hears.Held, Choices(saved).hears)
        choices.putBack()
        assertEquals("the old one does not come back", Hears.ByItself, Choices(saved).hears)
        saved.map += "microphoneHeld" to false
        assertEquals(Hears.ByItself, Choices(saved).hears)
        saved.map += "microphoneHeld" to "yes"
        assertEquals("nonsense", Hears.ByItself, Choices(saved).hears)
        // The screen that suits the phone was only on or off.
        for ((once, now) in listOf(true to Suits.Always, false to Suits.Unseen, "yes" to Suits.Unseen)) {
            saved.map.clear()
            saved.map += "fits" to once
            assertEquals("$once", now, Choices(saved).suits)
            assertEquals("$once, after a restart", now, Choices(saved).suits)
        }
    }

    @Test
    fun theEngineKnowsWhetherTheNetworkCosts() {
        assertEquals("no PC is there", emptyList<Boolean>(), engine.metered)
        model.metered(true)
        model.connect("a")
        assertEquals("before the connection begins", listOf(true), engine.metered)
        model.metered(true)
        model.metered(false)
        model.leave()
        model.metered(true)
        assertEquals("only what is new, and only while it matters", listOf(true, false), engine.metered)
        model.connect("a")
        assertEquals(listOf(true, false, true), engine.metered)
    }

    // The small sign

    private val upright = Box(0f, 0f, 400f, 900f)
    private val lying = Box(0f, 0f, 900f, 400f)

    /** The whole picture of a PC, in the middle of what is free. */
    private fun whole(open: Box): Box {
        val wide = minOf(open.width, open.height * 1.6f)
        val high = wide / 1.6f
        val (x, y) = (open.left + open.right) / 2 to (open.top + open.bottom) / 2
        return Box(x - wide / 2, y - high / 2, x + wide / 2, y + high / 2)
    }

    @Test
    fun theSmallSignCoversNothing() {
        val hole = Box(185f, 8f, 215f, 34f)
        val open = upright.copy(top = 38f)
        val everything = Box(-300f, -300f, 900f, 1200f)
        for (picture in listOf(whole(open), everything)) {
            assertEquals("beside the camera", Box(137f, 0f, 185f, 38f), spot(upright, open, picture, listOf(hole), 1f))
            assertEquals("a camera in the corner", Box(50f, 0f, 98f, 38f), spot(upright, open, picture, listOf(Box(20f, 8f, 50f, 34f)), 1f))
        }
        // The same phone lies.
        for (right in listOf(false, true)) {
            val side = if (right) Box(866f, 185f, 892f, 215f) else Box(8f, 185f, 34f, 215f)
            val rest = if (right) lying.copy(right = 862f) else lying.copy(left = 38f)
            val at = spot(lying, rest, everything, listOf(side), 1f)
            assertEquals(Box(if (right) 862f else 0f, 137f, if (right) 900f else 38f, 185f), at)
            assertFalse("the picture never comes there", at.meets(rest))
        }
        // No camera at the edge.
        for (screen in listOf(upright, lying)) {
            val picture = whole(screen)
            val at = spot(screen, screen, picture, emptyList(), 1f)
            assertFalse("$at", at.meets(picture))
            assertTrue("$at", at.width == 48f && at.height <= 48f)
        }
    }

    @Test
    fun onAPictureThatFillsThePhoneTheSignIsSmall() {
        val everything = Box(-300f, -300f, 1200f, 1200f)
        for (screen in listOf(upright, lying)) {
            val at = spot(screen, screen, everything, emptyList(), 2f)
            assertEquals("twice as many pixels", 64f, at.width)
            assertEquals("at the edge", 0f, at.top)
            assertEquals("in the middle", screen.width / 2, (at.left + at.right) / 2)
        }
        assertEquals("a camera that takes almost nothing", 32f, spot(upright, upright.copy(top = 10f), everything, listOf(Box(190f, 0f, 200f, 9f)), 1f).width)
    }

    /** It is never larger than a fingertip, always on the phone, and large enough for its dot. */
    @Test
    fun theSmallSignIsAlwaysOnThePhone() {
        val random = kotlin.random.Random(7)
        repeat(20_000) {
            val dp = 1f + random.nextFloat() * 3
            val screen = Box(0f, 0f, (300 + random.nextInt(700)) * dp, (300 + random.nextInt(700)) * dp)
            val strip = random.nextInt(60) * dp
            val along = random.nextFloat()
            fun hole(size: Float) = (size - 30 * dp) * along
            val edge = random.nextInt(4)
            val (open, camera) = when (edge) {
                0 -> screen.copy(top = strip) to Box(hole(screen.width), 0f, hole(screen.width) + 30 * dp, strip)
                1 -> screen.copy(left = strip) to Box(0f, hole(screen.height), strip, hole(screen.height) + 30 * dp)
                2 -> screen.copy(right = screen.right - strip) to Box(screen.right - strip, hole(screen.height), screen.right, hole(screen.height) + 30 * dp)
                else -> screen to null
            }
            val (x, y) = (random.nextFloat() - 0.7f) * screen.width to (random.nextFloat() - 0.7f) * screen.height
            val picture = Box(x, y, x + random.nextFloat() * 3 * screen.width, y + random.nextFloat() * 3 * screen.height)
            val at = spot(screen, open, picture, listOfNotNull(camera), dp)
            val said = "$screen $open $camera $picture $dp: $at"
            assertTrue(said, at.left >= -0.01f && at.top >= 0 && at.right <= screen.right + 0.01f && at.bottom <= screen.bottom)
            assertTrue(said, at.width in 23.9f * dp..48.1f * dp && at.height in 23.9f * dp..48.1f * dp)
            // A strip that is too thin for the sign does not count, and then it may lie below the camera.
            if (camera != null && strip > 24.5f * dp) {
                assertFalse("$said on the camera", at.meets(camera.copy(left = camera.left + 0.1f, right = camera.right - 0.1f, top = camera.top + 0.1f)))
                assertFalse("$said on the picture", at.meets(open.copy(left = open.left + 0.1f, top = open.top + 0.1f, right = open.right - 0.1f)))
            }
        }
    }
}
