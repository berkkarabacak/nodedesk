package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** Several PCs are open, and the person goes from one to another. */
class SwitchTest {
    private val ids = listOf("a", "b", "c", "d", "e")
    private val engine = FakeEngine(
        """{"e":"account","state":"in","email":"ann@example.com","problem":null,"name":"Phone","devices":[""" +
            ids.joinToString(",") { """{"id":"$it","name":"PC $it","platform":"windows","used":null,"here":"yes"}""" } + "]}",
    )
    private val choices = Choices(FakePreferences())
    private val copied = mutableListOf<String>()
    private val ears = object : Ears {
        override val there = true
        var hearing: Hearing? = null
        override fun begin(language: String?, hearing: Hearing) { this.hearing = hearing.also { it.ready() } }
        override fun finish() {}
        override fun drop() { hearing = null }
    }
    private var lock = false
    private val model = Model(engine, FakeGoogle(), choices, { Glass(2712, 120) }, copied::add, true, hasLock = { lock }, talk = Talk(ears, NoClock)) { true }

    private fun link(pc: String, state: LinkState, why: Why? = null) = model.on(Event.Link(state, why), pc)

    /** The person opens it from the list and sees it. */
    private fun open(pc: String): Remote {
        model.choose(pc)
        link(pc, LinkState.Connecting)
        link(pc, LinkState.Connected)
        model.on(Event.Displays(emptyList(), 1, files = true, microphone = true, copied = true, check = true), pc)
        model.on(Event.Picture(1920, 1200), pc)
        model.on(Event.Screen(ScreenState.Shown), pc)
        model.ready()
        return model.remote!!
    }

    private fun said() = engine.to.toList().also { engine.to.clear() }
    private fun open() = model.pcs.map { it.id }

    init {
        model.back()
    }

    @Test
    fun onlyThePcInFrontCostsAnythingAndNothingIsConnectedAnew() {
        val a = open("a")
        val b = open("b")
        assertEquals(listOf("a", "b"), open())
        assertEquals("b", engine.front)
        said()
        repeat(10) {
            model.choose("a")
            assertSame(a, model.remote)
            assertEquals("a", engine.front)
            assertEquals(listOf("b microphone false", """b {"t":"pause","on":true}""", """a {"t":"pause","on":false}""", "a microphone true"), said())
            model.choose("b")
            assertSame(b, model.remote)
            assertEquals(listOf("a microphone false", """a {"t":"pause","on":true}""", """b {"t":"pause","on":false}""", "b microphone true"), said())
        }
        assertEquals(Page.Remote, model.page)
    }

    @Test
    fun whatThePersonDoesNeverGetsToAnotherPc() {
        val a = open("a")
        open("b")
        said()
        // The fingers were still on the first one.
        model.send(Input.Release, a)
        model.send(Input.Text("only here"))
        assertEquals(listOf("""a {"t":"input","event":{"k":"release"}}""", """b {"t":"input","event":{"k":"text","text":"only here"}}"""), said())
        assertTrue(model.giveClipboard("copied"))
        model.show(Display(2, "Second", 1, 1))
        model.tell("open the letter")
        model.sendFiles(listOf(Opened("a.txt", 5, 40)), null)
        assertTrue(said().all { it.startsWith("b ") })
        model.home()
        said()
        model.send(Input.Text("nobody"))
        assertEquals(emptyList<String>(), said())
    }

    @Test
    fun wordsAreOnlyTypedWhereTheyWereSaid() {
        open("a")
        val typed = mutableListOf<String>()
        model.talk.type = { typed += "${model.remote?.id} $it" }
        assertFalse(model.switchTalk(null))
        assertTrue(model.talk.on)
        val late = ears.hearing!!
        late.partly("dear")
        open("b")
        assertFalse(model.talk.on)
        late.certain("dear Ann")
        assertEquals(emptyList<String>(), typed)
        assertEquals("the sound of the first one comes back", true, engine.to.last { it.startsWith("a ") && "sound" in it }.endsWith("true}"))
    }

    @Test
    fun aPictureThatIsPastedDoesNotFollowThePerson() {
        val a = open("a")
        var pressed = 0
        val picture = Pasting { pressed++ }
        model.wantsToPaste(picture)
        model.give(picture, ByteArray(3))
        open("b")
        assertNull(model.notice)
        said()
        model.on(Event.Copied(true), "a")
        assertEquals("nothing is pressed where nobody looks", 0, pressed)
        assertNull("nothing about a PC that nobody looks at", model.notice)
        assertNull(a.pasting)
    }

    @Test
    fun aPcThatGoesAwayBehindDisturbsNobody() {
        val a = open("a")
        val b = open("b")
        link("a", LinkState.Reconnecting)
        link("a", LinkState.Ended, Why.Unreachable)
        model.on(Event.Admin(false), "a")
        assertSame(b, model.remote)
        assertTrue(b.usable)
        assertNull(model.notice)
        assertFalse(a.there)
        assertEquals(listOf("a", "b"), open())
        said()
        // Whoever goes there wants it back.
        model.choose("a")
        assertNotSame(a, model.remote)
        assertEquals("a", model.remote!!.id)
        assertEquals(listOf("a", "b"), open())
        assertTrue(said().any { it.startsWith("b ") && "pause" in it })
        assertTrue(engine.calls.last { it.startsWith("connect") }.startsWith("connect a "))
    }

    @Test
    fun oneThatEndedForAReasonSaysItFirst() {
        val a = open("a")
        open("b")
        link("a", LinkState.Ended, Why.Off)
        engine.calls.clear()
        model.choose("a")
        assertSame(a, model.remote)
        assertEquals(Why.Off, a.why)
        assertTrue(engine.calls.none { it.startsWith("connect") })
    }

    @Test
    fun theListClosesNothingAndTheCrossClosesOne() {
        open("a")
        val b = open("b")
        said()
        model.home()
        assertNull(model.remote)
        assertNull(engine.front)
        assertEquals(Page.Home, model.page)
        assertEquals(listOf("b microphone false", """b {"t":"pause","on":true}"""), said())
        assertEquals(listOf("a", "b"), open())
        model.choose("a")
        said()
        model.close(b)
        assertEquals(listOf("b disconnect"), said())
        assertEquals("a", model.remote!!.id)
        assertEquals(Page.Remote, model.page)
        link("b", LinkState.Ended, Why.Closed)
        assertEquals(listOf("a"), open())
        model.leave()
        assertEquals(emptyList<String>(), open())
        assertEquals(Page.Home, model.page)
    }

    @Test
    fun theOneNotUsedForLongestMakesRoom() {
        for (pc in ids.take(MOST_PCS)) open(pc)
        model.choose("a")
        said()
        open("e")
        assertEquals(listOf("a", "c", "d", "e"), open())
        assertEquals(1, said().count { it == "b disconnect" })
        assertEquals("e", model.remote!!.id)
        assertEquals(R.string.notice_most, model.notice)
    }

    @Test
    fun theNextOneComesAfterTheLastOne() {
        open("a")
        assertNull("there is no other one", model.beside(1))
        open("b")
        open("c")
        assertEquals("a", model.beside(1)!!.id)
        assertEquals("b", model.beside(-1)!!.id)
        model.home()
        assertNull(model.beside(1))
    }

    @Test
    fun whoeverLeavesTheAppOnlyKeepsThePcInFront() {
        open("a")
        val b = open("b")
        said()
        model.away()
        assertTrue("a disconnect" in said())
        // The engine says so later, and it stays open for the person.
        link("a", LinkState.Ended, Why.Closed)
        assertEquals(listOf("a", "b"), open())
        model.back()
        assertSame(b, model.remote)
        assertTrue(said().none { it.startsWith("a ") })
        engine.calls.clear()
        model.quality(Quality.Sharp)
        assertTrue("nothing goes to one that sleeps", said().none { it.startsWith("a ") })
        model.choose("a")
        assertTrue(engine.calls.any { it.startsWith("connect a ") })
        link("a", LinkState.Connecting)
        link("a", LinkState.Connected)
        assertTrue(model.remote!!.there)
        // After a long time all of them end.
        model.leaveAll()
        assertEquals(emptyList<String>(), open())
        assertEquals(Page.Home, model.page)
    }

    @Test
    fun filesThatNeedTheConnectionKeepIt() {
        val a = open("a")
        open("b")
        model.on(Event.Files(Job.Send, Going.Moving, "a.txt", 1, 1, 0, 5, null), "a")
        said()
        model.away()
        assertFalse(a.asleep)
        assertFalse("a disconnect" in said())
    }

    @Test
    fun aChoiceCountsForEveryOpenPc() {
        open("a")
        open("b")
        said()
        model.sound(false)
        assertEquals(listOf("""a {"t":"sound","on":false}""", """b {"t":"sound","on":false}"""), said())
        model.dark(true)
        assertEquals("only the one that the person sees", listOf("""b {"t":"dark","on":true}"""), said())
    }

    @Test
    fun theLockIsOnlyForANewConnection() {
        open("a")
        open("b")
        lock = true
        choices.locked = true
        model.choose("a")
        assertFalse(model.unlocking)
        assertEquals("a", model.remote!!.id)
        model.choose("c")
        assertTrue(model.unlocking)
        assertEquals(listOf("a", "b"), open())
        model.lockShown()
        model.lockClosed(true)
        assertEquals("c", model.remote!!.id)
        // It ended while nobody saw the app.
        model.away()
        model.back()
        model.choose("a")
        assertTrue(model.unlocking)
        model.lockClosed(false)
        assertEquals("c", model.remote!!.id)
    }

    @Test
    fun theSoundCheckEndsWithItsPc() {
        val a = open("a")
        model.check(true)
        assertTrue(a.checking)
        said()
        open("b")
        assertFalse(a.checking)
        assertTrue("""a {"t":"check","on":false}""" in said())
    }

    @Test
    fun signingOutClosesEveryPc() {
        open("a")
        open("b")
        model.on(Event.Account(AccountState.Out, null, null, "Phone", emptyList()), null)
        assertEquals(emptyList<String>(), open())
        assertNull(model.remote)
        assertEquals(Page.Home, model.page)
    }

    @Test
    fun aLateEndOfTheSamePcDoesNotCloseItsNewConnection() {
        open("a")
        model.leave()
        model.choose("a")
        link("a", LinkState.Ended, Why.Closed)
        assertEquals(listOf("a"), open())
        link("a", LinkState.Connecting)
        link("a", LinkState.Connected)
        assertTrue(model.remote!!.there)
    }

    @Test
    fun anEventSaysWhichPcItIsAbout() {
        val told = told("""{"e":"link","state":"connected","pc":"b"}""")!!
        assertEquals("b", told.pc)
        assertEquals(LinkState.Connected, (told.event as Event.Link).state)
        assertNull(told("""{"e":"waking"}""")!!.pc)
    }

    @Test
    fun thePersonFindsTheSamePlaceAgain() {
        val before = Viewport()
        val upright = Box(0f, 0f, 1000f, 2000f)
        before.room(upright, upright)
        assertNull("nothing to see yet", before.place)
        before.picture(1600, 1000)
        before.zoom(3f, 300f, 900f)
        val place = before.place!!
        val again = Viewport()
        assertFalse(again.back(place))
        again.picture(1600, 1000)
        again.room(upright, upright)
        assertTrue(again.back(place))
        assertEquals(before.zoom, again.zoom, 0.001f)
        assertEquals(before.left, again.left, 1f)
        assertEquals(before.top, again.top, 1f)
        // The phone was turned meanwhile: the same is in the middle.
        val lying = Box(0f, 0f, 2000f, 1000f)
        val turned = Viewport()
        turned.picture(1600, 1000)
        turned.room(lying, lying)
        assertTrue(turned.back(place))
        assertEquals(place.x.toFloat(), turned.pcX(1000f).toFloat(), 40f)
    }

    @Test
    fun theCardsFitOnEveryPhone() {
        assertEquals(2, cardsBeside(330f, 1f))
        assertEquals("large letters", 1, cardsBeside(330f, 2f))
        assertEquals(4, cardsBeside(700f, 1f))
        assertEquals(1, cardsBeside(100f, 1f))
    }

    @Test
    fun theNameStandsOnlyWhereThereIsRoom() {
        assertFalse(both(false, 150f))
        assertTrue("it does not come and go", both(true, 150f))
        assertTrue(both(false, 180f))
        assertFalse(both(true, 130f))
    }

    @Test
    fun theButtonForTheOthersIsNeverLeftOut() {
        for (width in 160..700 step 20) {
            val bar = fitting(listOf(Others) + FIRST_TOOLS, listOf(Others) + FIRST_SHORTCUTS, width.toFloat())
            assertTrue("$width: $bar", bar.size < 2 || Others in bar)
        }
        // Beside the round button there is room for it and for as many as the person can choose.
        val all = cluster(Wanted(1080f, 2200f, 168f, 3f, MOST_SHORTCUTS + 1, right = true, down = 0.7f), emptyList())!!
        assertEquals(MOST_SHORTCUTS + 1, all.shortcuts.size)
    }
}
