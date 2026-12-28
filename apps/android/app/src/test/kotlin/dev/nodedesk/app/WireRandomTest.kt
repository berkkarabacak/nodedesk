package dev.nodedesk.app

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.ZoneOffset
import kotlin.random.Random

/** Values that nobody expects at the place where they stand. Always new ones, or a list could end up inside itself. */
private val ODD get() = listOf(
    JSONObject.NULL, true, "", "7", "ünd \ud83d \u0000", "x".repeat(5_000), -1, 0, 1, 1025, 65_536, Int.MAX_VALUE, Int.MIN_VALUE,
    4_294_967_295, Long.MAX_VALUE, Long.MIN_VALUE, 1e300, 0.5, JSONArray(), JSONObject(), JSONArray(listOf(1, "a", JSONObject.NULL)),
)

class WireRandomTest {
    private val examples = EXAMPLES.mapNotNull { passedOn(it.getString("to"), it.getJSONObject("json")) }.map { "$it" }

    /** Every value in it, with a way to put another one there. `null` takes it away. */
    private fun places(it: Any): List<Pair<Any, (Any?) -> Unit>> = when (it) {
        is JSONObject -> it.keys().asSequence().toList().flatMap { key -> listOf<Pair<Any, (Any?) -> Unit>>(it[key] to { new -> it.put(key, new) }) + places(it[key]) }
        is JSONArray -> (0 until it.length()).flatMap { n ->
            listOf<Pair<Any, (Any?) -> Unit>>(it[n] to { new -> if (new == null) it.remove(n) else it.put(n, new) }) + places(it[n])
        }
        else -> emptyList()
    }

    /** Another value, a missing or a second one. */
    private fun Random.changed(json: String): String {
        val whole = JSONObject(json)
        repeat(if (nextInt(4) > 0) 1 else 3) {
            val all = places(whole)
            if (all.isEmpty()) return@repeat
            val (value, put) = all.random(this)
            when (nextInt(6)) {
                0 -> put(null)
                1 -> if (value is JSONArray && value.length() > 0) value.put(value[0]) else put(all.random(this).first.takeIf { it !is JSONObject && it !is JSONArray })
                else -> put(ODD.random(this))
            }
        }
        return "$whole"
    }

    /** Letters are missing, are too many or are others. */
    private fun Random.damaged(json: String): String {
        val text = StringBuilder(json)
        repeat(nextInt(1, 5)) {
            val at = nextInt(text.length + 1)
            when (nextInt(4)) {
                0 -> text.insert(at, "{}[]\",:\\0-9eE.\u0000\ud83d".random(this))
                1 -> text.delete(at, minOf(text.length, at + nextInt(1, 9)))
                2 -> if (at < text.length) text.setCharAt(at, nextInt(32, 400).toChar())
                else -> if (nextInt(5) == 0) text.setLength(at)
            }
        }
        return "$text"
    }

    /** As much as the pages do with an event before they draw it. */
    private class App(random: Random) {
        private val saved = FakePreferences()
        private val now = 1_798_400_000L
        private val view = Viewport().apply { Box(0f, 0f, 1080f, 2400f).let { room(it, it) }; fills = random.nextBoolean() }
        private val gestures = Gestures(view, Outbox {}, 2.5f, {}, {}).apply { touchpad = random.nextBoolean() }
        private val model = Model(FakeEngine("{}"), FakeGoogle(), Choices(saved), { Glass(2712, 120) }, {}, true) { true }

        init {
            model.back()
        }

        fun gets(event: Event) {
            if (model.remote == null) {
                model.on(event("""{"e":"account","state":"in","email":null,"problem":null,"name":"","devices":[{"id":"b2","name":"PC","platform":"windows"}]}""")!!)
                model.connect("b2")
                for (state in listOf(LinkState.Connecting, LinkState.Connected)) model.on(Event.Link(state, null))
                model.remote!!.field = { area -> area?.let { view.reveal(it, 5, 5, 60f, 100f) } }
            }
            model.on(event)
            for (device in model.account.devices) {
                listOfNotNull(status(device, true, true)?.at, device.used).forEach { ago(it, now, ZoneOffset.UTC) }
            }
            assertTrue("the list needs another key for each row", model.account.devices.run { distinctBy { it.id }.size == size })
            val remote = model.remote ?: return
            remote.asked
            remote.offer?.let { words(it) }
            remote.jobs.values.forEach { words(it, remote.name) }
            remote.displays.find { it.id == remote.display }?.let { view.screen(it.width, it.height) }
            remote.picture?.let { view.picture(it.width, it.height) }
            gestures.pointer(remote.cursor.x, remote.cursor.y)
            val shape = remote.shape
            if (shape != null) assertTrue(shape.width in 1..1024 && shape.height in 1..1024 && shape.colors.size == shape.width * shape.height)
            for (number in listOf(view.left, view.top, view.zoom, view.width, view.height, view.scale, view.pointer(shape?.width ?: 1, 60f, true)))
                assertTrue("$number", number.isFinite())
        }
    }

    @Test
    fun damagedEventsNeverStopTheApp() {
        val random = Random(28)
        var app = App(random)
        var read = 0
        repeat(40_000) { round ->
            val example = examples.random(random)
            val json = when (random.nextInt(8)) {
                0 -> example
                1 -> random.damaged(example)
                else -> random.changed(example)
            }
            if (round % 50 == 0) app = App(random)
            try {
                event(json)?.let { read++; app.gets(it) }
            } catch (wrong: Throwable) {
                throw AssertionError("number $round: ${json.take(2000)}", wrong)
            }
        }
        // Otherwise nothing would be tested but that damaged text cannot be read.
        assertTrue("$read", read > 10_000)
    }
}
