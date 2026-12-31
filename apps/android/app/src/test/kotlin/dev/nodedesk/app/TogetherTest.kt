package dev.nodedesk.app

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TogetherTest {
    private val engine = object : Engine by FakeEngine("{}") {
        var all: JSONObject? = JSONObject()
        var on = true
        val kept = mutableListOf<String>()
        override fun settings() = JSONObject().put("on", on).put("all", all ?: JSONObject.NULL).toString()
        override fun keepSettings(changes: String) {
            kept += changes
            val new = JSONObject(changes)
            for (name in new.keys()) all?.put(name, new.get(name))
        }
        override fun shareSettings(on: Boolean) {
            this.on = on
            all = if (on) JSONObject() else null
        }
    }
    private val saved = FakePreferences()
    private val clock = FakeClock()
    private var choices = Choices(saved)
    private var together = Together(engine, choices, clock) { it() }

    private fun restart() {
        choices = Choices(saved)
        together = Together(engine, choices, clock) { it() }
    }

    private fun others(vararg changes: Pair<String, Any>) {
        for ((name, value) in changes) engine.all!!.put(name, value)
        together.look()
    }

    @Test
    fun `a change goes out once the person rests`() {
        together.look()
        for (speed in listOf(1.25f, 1.5f, 1.75f)) {
            choices.pointerSpeed = speed
            clock.pass(100)
        }
        choices.quality = Quality.Sharp
        assertEquals(emptyList<String>(), engine.kept)
        clock.pass(1000)
        val one = JSONObject(engine.kept.single())
        assertEquals(setOf("phone.pointerSpeed", "phone.quality"), one.keys().asSequence().toSet())
        assertEquals(1.75, one.getDouble("phone.pointerSpeed"), 0.0)
        assertEquals("sharp", one.getString("phone.quality"))
        choices.fills = true
        together.flush()
        assertEquals("the app goes away", """{"phone.fills":true}""", engine.kept.last())
        together.flush()
        assertEquals(2, engine.kept.size)
    }

    @Test
    fun `what protects this phone or belongs to it stays here`() {
        together.look()
        choices.locked = true
        choices.clipboard = false
        choices.sound = false
        choices.silentPc = true
        choices.hears = Hears.Held
        choices.microphone = false
        choices.refused = true
        choices.writes = Writes.Phone
        choices.tongue = "de"
        choices.news = false
        choices.buttonDown = 0.2f
        together.flush()
        assertEquals(emptyList<String>(), engine.kept)
        others("phone.locked" to false, "phone.clipboard" to true, "phone.microphone" to true, "locked" to false)
        assertTrue(choices.locked && !choices.clipboard && !choices.microphone)
    }

    @Test
    fun `what another phone has chosen counts here and after a restart`() {
        choices.touchpad = false
        others(
            "phone.shade" to "Light", "phone.pointerSpeed" to 2, "phone.tools" to "Keyboard,Speak", "phone.touchpad" to JSONObject.NULL,
            "phone.hold" to 99, "phone.turning" to "Sideways", "phone.fills" to "yes", "phone.new" to 7, "pc.quality" to "saver",
        )
        repeat(2) {
            assertEquals(Shade.Light, choices.shade)
            assertEquals(2f, choices.pointerSpeed)
            assertTrue("it was put back", choices.touchpad)
            assertEquals("nonsense changes nothing", listOf(0.4f, Turning.Phone, false), listOf(choices.hold, choices.turning, choices.fills))
            assertEquals(Quality.Auto, choices.quality)
            restart()
        }
        together.flush()
        assertEquals("nobody says again what they have just heard", emptyList<String>(), engine.kept)
    }

    @Test
    fun `whoever joins keeps what the others do not know`() {
        choices.quality = Quality.Sharp
        choices.vibration = false
        choices.sound = false
        restart()
        others("phone.quality" to "saver")
        assertEquals(Quality.Saver, choices.quality)
        together.flush()
        assertEquals("""{"phone.vibration":false}""", engine.kept.single())
    }

    @Test
    fun `nothing older takes the place of a change`() {
        others("phone.fills" to false)
        choices.fills = true
        together.look()
        assertTrue(choices.fills)
        assertEquals(true, engine.all!!.get("phone.fills"))
    }

    @Test
    fun `a shortcut made just before joining does not take the place of the others`() {
        choices.keep(Mine(name = "Run", key = Vk.F1 + 12))
        val theirs = Mine(1, "Mail", setOf(Vk.CTRL), Vk.F1 + 13)
        others("mine" to json(listOf(theirs)))
        assertEquals(listOf("Mail", "Run"), choices.mine.map { it.name })
        together.flush()
        assertTrue(engine.kept.single().contains("Mail"))
    }

    @Test
    fun `everything is put back on all phones, but the shortcuts stay`() {
        together.look()
        choices.keep(Mine(name = "Run", key = Vk.F1 + 12))
        choices.shade = Shade.Light
        together.flush()
        choices.putBack()
        together.flush()
        assertTrue(engine.all!!.isNull("phone.shade") && engine.all!!.getString("mine").contains("Run"))
        together.look()
        assertEquals(Shade.Dark, choices.shade)
        assertEquals(1, choices.mine.size)
    }

    @Test
    fun `shortcuts of two phones are put together once`() {
        val f13 = Vk.F1 + 12
        val theirs = listOf(Mine(1, "Mail", setOf(Vk.CTRL), f13), Mine(4, "Same", emptySet(), f13 + 1))
        choices.keep(Mine(name = "Run", key = f13 + 2))
        choices.keep(Mine(name = "Same", key = f13 + 1))
        val (run, same) = choices.mine
        choices.action(true, Gesture.Hold, run)
        choices.shortcuts(listOf(run, same))
        others("mine" to json(theirs))
        val five = run.copy(id = 5)
        assertEquals(theirs + five, choices.mine)
        assertEquals("the gesture still does the same", five, choices.actions(true)[Gesture.Hold])
        assertEquals(listOf(five, theirs[1]), choices.shortcuts)
        together.flush()
        assertEquals(setOf("mine", "phone.padActions", "phone.shortcuts"), JSONObject(engine.kept.single()).keys().asSequence().toSet())
        // One that somebody deletes later is gone everywhere.
        restart()
        others("mine" to json(theirs))
        assertEquals(theirs, choices.mine)
    }

    @Test
    fun `whoever turns it off keeps their settings`() {
        others("phone.shade" to "Light")
        together.turn(false)
        together.look()
        assertFalse(together.on)
        assertEquals(Shade.Light, choices.shade)
        choices.shade = Shade.Dark
        together.flush()
        engine.all = null
        together.look()
        assertEquals(Shade.Dark, choices.shade)
        // Later it joins like a new phone.
        together.turn(true)
        others("phone.shade" to "Phone")
        assertTrue(together.on)
        assertEquals(Shade.Phone, choices.shade)
    }

    @Test
    fun `an engine that cannot tell yet changes nothing`() {
        choices.keep(Mine(name = "Run", key = Vk.F1 + 12))
        others()
        together.flush()
        val quiet = Together(FakeEngine("{}"), choices, clock) { it() }
        quiet.look()
        others("mine" to "[]")
        assertEquals("it knew the others already", emptyList<Mine>(), choices.mine)
    }
}
