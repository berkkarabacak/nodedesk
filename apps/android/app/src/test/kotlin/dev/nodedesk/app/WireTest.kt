package dev.nodedesk.app

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** An example of everything that was ever said between the two sides and the app. crates/wire/tests/messages.rs explains it. */
val EXAMPLES = JSONArray(File("../../../crates/wire/tests/messages.json").readText()).let { list -> List(list.length()) { list.getJSONObject(it) } }

/** What the engine passes on to the app: its own events, and what the PC said. `null` for what goes to the PC. */
fun passedOn(to: String, json: JSONObject) = when (to) {
    "app" -> json
    "viewer" -> JSONObject().put("e", "message").put("message", json)
    else -> null
}

class WireTest {
    @Test
    fun aMissingLibraryIsNoticedWithoutACrash() {
        // It is made for phones, so it is not on the PC that runs the tests.
        assertFalse(Core.ready)
    }

    /** The order of the fields does not matter. */
    private fun fields(it: Any): Any = if (it is JSONObject) it.keys().asSequence().associateWith { key -> fields(it[key]) } else if (it is JSONArray) List(it.length()) { n -> fields(it.get(n)) } else it
    private fun assertJson(expected: String, actual: String) = assertEquals(fields(JSONObject(expected)), fields(JSONObject(actual)))

    @Test
    fun inputsAreWrittenAsThePcReadsThem() {
        val forms = mapOf(
            Input.Move(1, 65535) to """{"k":"move","x":1,"y":65535}""",
            Input.Nudge(-3, 4) to """{"k":"nudge","dx":-3,"dy":4}""",
            Input.Press(Button.Right, true) to """{"k":"button","button":"right","down":true}""",
            Input.Wheel(0, -120) to """{"k":"wheel","dx":0,"dy":-120}""",
            Input.Key(0x5B, false) to """{"k":"key","vk":91,"down":false}""",
            Input.Text("Çağrı 👋 \"\\\n") to """{"k":"text","text":"Çağrı 👋 \"\\\n"}""",
            Input.Release to """{"k":"release"}""",
        )
        for ((input, form) in forms) assertJson("""{"t":"input","event":$form}""", input.json())
    }

    @Test
    fun settingsAreWrittenAsThePcReadsThem() {
        assertJson("""{"t":"pause","on":true}""", Say.pause(true))
        assertJson("""{"t":"sound","on":false}""", Say.sound(false))
        assertJson("""{"t":"quiet","on":true}""", Say.quiet(true))
        assertJson("""{"t":"dark","on":true}""", Say.dark(true))
        val room = Space(2184, 1968, 367)
        assertJson("""{"t":"fit","on":true,"width":2184,"height":1968,"dots":367}""", Say.fit(room))
        assertJson("""{"t":"fit","on":true,"width":2184,"height":1968,"dots":367,"size":[1920,1440],"scale":175}""", Say.fit(room, Size(1920, 1440), 175))
        assertJson("""{"t":"fit","on":true,"width":2184,"height":1968,"dots":367,"unseen":true}""", Say.fit(room, unseen = true))
        assertJson("""{"t":"fit","on":false}""", Say.unfit())
        assertJson("""{"t":"display","id":4294967295}""", Say.display(4294967295))
        assertJson("""{"t":"quality","level":"saver"}""", Say.quality(Quality.Saver))
        assertJson("""{"t":"fields","on":true}""", Say.fields(true))
        assertJson("""{"t":"clipboard","text":"a\nb"}""", Say.clipboard("a\nb"))
        assertJson("""{"t":"helper","order":{"k":"say","text":"Open \"Mail\""}}""", Say.tell("Open \"Mail\""))
        assertJson("""{"t":"helper","order":{"k":"go"}}""", Say.goOn())
        assertJson("""{"t":"helper","order":{"k":"stop"}}""", Say.stop())
        assertJson("""{"t":"check","on":true}""", Say.check(true))
        assertJson("""{"t":"chime"}""", Say.chime())
        assertJson("""{"t":"cable"}""", Say.cable())
    }

    @Test
    fun thePcSaysWhichSoundItUses() {
        fun read(message: String) = event("""{"e":"message","message":$message}""")
        val all = """[{"id":"a","name":"Desk","used":false},{"id":"b","name":"Cable","used":true}]"""
        assertEquals(Event.Devices(null, "Cable"), read("""{"t":"devices","speakers":[],"microphones":$all}"""))
        assertEquals(Event.Devices("Cable", null), read("""{"t":"devices","speakers":$all}"""))
        assertEquals(Event.Levels(0, 100), read("""{"t":"levels","speaker":-3,"microphone":300}"""))
    }

    @Test
    fun everyMessageOfEveryVersionIsRead() {
        for (line in EXAMPLES) {
            val json = passedOn(line.getString("to"), line.getJSONObject("json")) ?: continue
            val read = event("$json")
            when {
                // The engine answers these itself, and the last two are only for a browser.
                json.optJSONObject("message")?.optString("t") in listOf("file", "paste", "alive", "ground", "film", "direct") -> assertNull("$json", read)
                !line.has("reads") -> assertNotNull("$json", read)
                line.isNull("reads") -> assertNull("$json", read)
                else -> assertEquals("$json", event("${passedOn(line.getString("to"), line.getJSONObject("reads"))}"), read)
            }
        }
    }

    /** The names of the fields, what kind of value they have, and the words that both sides have to know. */
    private fun form(name: String, it: Any): Any = when (it) {
        is JSONObject -> it.keys().asSequence().filter { key -> key != "at" }.associateWith { key -> form(key, it[key]) }
        is Number -> "number"
        is JSONArray -> List(it.length()) { n -> form(name, it.get(n)) }
        is String -> if (name in listOf("t", "k", "button", "level")) it else "text"
        else -> it
    }

    @Test
    fun everythingThatThePhoneSaysIsUnderstoodByThePc() {
        val understood = EXAMPLES.filter { it.getString("to") == "host" && !it.has("reads") }.map { form("", it.getJSONObject("json")) }
        val inputs = Button.entries.map { Input.Press(it, true) } +
            listOf(Input.Move(1, 2), Input.Nudge(1, 2), Input.Press(Button.Left, false), Input.Wheel(1, 2), Input.Key(9, true), Input.Text("a"), Input.Release)
        val said = inputs.map { it.json() } + Quality.entries.map(Say::quality) + listOf(true, false).flatMap { listOf(Say.pause(it), Say.sound(it), Say.quiet(it), Say.dark(it), Say.fields(it)) } +
            listOf(Say.display(2), Say.clipboard("a"), Say.tell("a"), Say.goOn(), Say.stop(), Say.fit(Space(1, 2, 3)), Say.fit(Space(1, 2, 3), unseen = true), Say.fit(Space(1, 2, 3), Size(4, 5), 100), Say.unfit())
        for (json in said) assertTrue("$json has no line in messages.json", form("", JSONObject(json)) in understood)
    }

    @Test
    fun eventsAreRead() {
        assertEquals(Event.Changed("ab", null), event("""{"e":"changed","id":"ab","problem":null}"""))
        assertEquals(Event.Changed("ab", Problem.NoInternet), event("""{"e":"changed","id":"ab","problem":"noInternet"}"""))
        assertEquals(Event.Link(LinkState.Reconnecting, null), event("""{"e":"link","state":"reconnecting"}"""))
        assertEquals(Event.Link(LinkState.Ended, Why.EndedThere), event("""{"e":"link","state":"ended","why":"endedThere"}"""))
        assertEquals(Event.Waking, event("""{"e":"waking"}"""))
        assertEquals(Event.Settings, event("""{"e":"settings"}"""))
        assertEquals(Event.Stats(35, Road.Direct), event("""{"e":"stats","fps":30,"ms":35,"direct":true,"kbps":4000}"""))
        fun way(detour: String) = (event("""{"e":"stats","fps":30,"ms":35,"direct":false,"kbps":4000$detour}""") as Event.Stats).road
        assertEquals(listOf(null, Road.VpnHere, Road.VpnThere, Road.Other, Road.Other), listOf("", "vpnHere", "vpnThere", "other", "moon").map { way(if (it == "") "" else ""","detour":"$it"""") })
        val one = """[{"id":1,"name":"Built-in","width":2880,"height":1800,"primary":true}]"""
        val displays = Event.Displays(listOf(Display(1, "Built-in", 2880, 1800)), 1)
        fun said(message: String) = event("""{"e":"message","message":$message}""")
        assertEquals(displays.copy(files = false, microphone = false, door = false, copied = false, dark = false, check = false, cable = false, speech = emptyList(), fit = false), said("""{"t":"welcome","version":1,"name":"PC","displays":$one,"display":1}"""))
        assertEquals(displays.copy(files = true, microphone = true, door = true, copied = true, dark = true, check = true, cable = true, speech = listOf("en", "it"), fit = true), said("""{"t":"welcome","displays":$one,"display":1,"files":true,"microphone":true,"door":true,"copied":true,"dark":true,"check":true,"cable":true,"speech":["en","it"],"fit":true}"""))
        assertEquals(Event.Cabling(Cable.Ready), said("""{"t":"cable","state":"ready"}"""))
        assertEquals(Event.Cabling(Cable.Failed), said("""{"t":"cable","state":"asleep"}"""))
        assertEquals(Event.Speech(3, "Hi", sure = true, end = false), said("""{"t":"speech","turn":3,"text":"Hi","sure":true}"""))
        val fit = Event.Fit(true, size = Size(1080, 1920), scale = 175, sizes = listOf(Size(1080, 1920), Size(720, 1280)), scales = listOf(100, 175))
        assertEquals(fit, said("""{"t":"fit","on":true,"size":[1080,1920],"scale":175,"sizes":[[1080,1920],[720,1280]],"scales":[100,175]}"""))
        assertEquals(Event.Fit(false), said("""{"t":"fit","on":false}"""))
        assertEquals(Event.Fit(false, taken = true), said("""{"t":"fit","on":false,"taken":true}"""))
        assertEquals(Event.Dark(false), said("""{"t":"dark","on":false}"""))
        assertEquals(Event.Microphone(true), said("""{"t":"microphone","on":true}"""))
        assertEquals(displays, said("""{"t":"displays","displays":$one,"display":1}"""))
        assertEquals(Event.Picture(1920, 1200), said("""{"t":"picture","width":1920,"height":1200}"""))
        assertEquals(Event.Screen(ScreenState.Locked), said("""{"t":"screen","state":"locked"}"""))
        assertEquals(Event.Admin(false), said("""{"t":"admin","all":false}"""))
        assertEquals(Event.Admin(true), said("""{"t":"admin","all":true}"""))
        assertEquals(Event.Cursor(7, 9, true), said("""{"t":"cursor","x":7,"y":9,"shown":true}"""))
        assertEquals(Event.Clipboard("hi"), said("""{"t":"clipboard","text":"hi"}"""))
        assertEquals(Event.Share(false), said("""{"t":"share","on":false}"""))
        assertEquals(Event.Copied(true), event("""{"e":"copied","there":true}"""))
        assertEquals(Event.Helper(HelperState.Paused), said("""{"t":"helper","state":"paused"}"""))
        assertEquals(Event.HelperLine(true, Who.Step, "Clicks"), said("""{"t":"helperLine","first":true,"who":"step","text":"Clicks"}"""))
        assertEquals("a newer kind", Event.HelperLine(false, Who.Helper, "Meow"), said("""{"t":"helperLine","who":"cat","text":"Meow"}"""))
        val listed = listOf(Listed("a.txt", 5_000_000_000))
        assertEquals(Event.Offer(3, listed, true, false), said("""{"t":"files","offer":3,"files":[{"name":"a.txt","size":5000000000}],"folders":true}"""))
        assertEquals(Event.Offer(-1, listOf(), false, false), said("""{"t":"files","offer":4294967295,"files":[]}"""))
        fun files(more: String) = event("""{"e":"files","name":"a.txt","nth":1,"count":2,"bytes":3,"size":5000000000,$more}""")
        val moving = Event.Files(Job.Send, Going.Moving, "a.txt", 1, 2, 3, 5_000_000_000, null)
        assertEquals(moving, files(""""job":"send","state":"moving""""))
        val failed = moving.copy(job = Job.Save, state = Going.Failed)
        assertEquals(failed.copy(why = Trouble.Full), files(""""job":"save","state":"failed","why":"full""""))
        assertEquals("a newer reason", failed.copy(why = Trouble.Failed), files(""""job":"save","state":"failed","why":"moon""""))
    }

    @Test
    fun filesForOtherPcsAreRead() {
        val moving = """{"id":"j1","out":true,"with":{"id":"a","name":"Office"},"state":"moving","why":null,"name":null,"files":3,"nth":2,"bytes":5,"size":5000000000,"left":70,"direct":false}"""
        val waiting = """{"id":"j2","out":true,"with":{"id":"a","name":"Office"},"state":"waiting","why":"noInternet","name":"a.txt","files":1,"nth":0,"bytes":0,"size":9,"left":null,"direct":null}"""
        val done = """{"id":"p1","out":true,"with":{"id":"a","name":"Office"},"at":1798400000,"state":"done","why":null,"name":null,"files":3,"size":9,"failed":1,"first":{"name":"b.txt","why":"inUse"},"left":2,"again":true,"open":false}"""
        fun post(jobs: String, past: String = "") = event("""{"e":"post","jobs":[$jobs],"past":[$past],"older":["b"]}""") as Event.Post
        val office = Goal("a", "Office")
        val one = Giving("j1", office, Phase.Moving, null, null, 3, 2, 5, 5_000_000_000, 70, false)
        val two = Giving("j2", office, Phase.Waiting, Holds.NoInternet, "a.txt", 1, 0, 0, 9, null, null)
        val past = Given("p1", office, 1798400000, End.Done, null, null, 3, 9, 1, Missing("b.txt", Reason.InUse), 2, true)
        assertEquals(Event.Post(listOf(one, two), listOf(past), setOf("b")), post("$moving,$waiting", done))
        fun String.here() = replace("\"out\":true", "\"out\":false")
        assertEquals("they come to this phone", Event.Post(listOf(one.copy(out = false)), listOf(past.copy(out = false)), setOf("b")), post(moving.here(), done.here()))
        // What a newer version or a damaged file says costs only that one.
        val strange = listOf(moving.replace("moving", "flying"), moving.replace("true", "7"), "7", "{}", moving.replace("\"id\":\"a\"", "\"no\":1"))
        assertEquals(listOf(two), post((strange + waiting).joinToString(",")).jobs)
        assertEquals(listOf(past), post("", listOf("[]", done.replace("1798400000", "null"), done.replace("done", "lost"), done).joinToString(",")).past)
        assertEquals(Holds.Away, post(waiting.replace("noInternet", "tired")).jobs.single().why)
        assertEquals(listOf(Holds.Far, Holds.Paused), listOf("far", "paused").map { post(waiting.replace("noInternet", it)).jobs.single().why })
        assertEquals(Phase.Reading, post(moving.replace("moving", "reading")).jobs.single().step)
        assertEquals(past.copy(same = 2), post("", done.replace("\"left\":2", "\"same\":2,\"left\":2")).past.single())
        assertEquals(Reason.Failed, post("", done.replace("inUse", "tired")).past.single().first?.why)
        assertEquals(Event.Post(), event("""{"e":"post"}"""))
    }

    @Test
    fun aFieldForTextIsReadAlsoWithoutItsPlace() {
        fun field(more: String) = event("""{"e":"message","message":{"t":"field","at":7$more}}""")
        assertEquals(Event.Field(Area(0, 5, 65535, 90)), field(""","area":{"left":0,"top":5,"right":65535,"bottom":90}"""))
        for (area in listOf(
            "", ""","area":null""", ""","area":7""", ""","area":{"left":0,"top":5,"right":65535}""", ""","area":{"left":9,"top":5,"right":9,"bottom":90}""",
            ""","area":{"left":-1,"top":5,"right":9,"bottom":90}""", ""","area":{"left":0,"top":5,"right":65536,"bottom":90}""",
        )) assertEquals(area, Event.Field(null), field(area))
    }

    @Test
    fun thePointerIsReadPixelByPixel() {
        // Two pixels: opaque red and half transparent blue.
        val shape = """{"t":"cursorShape","width":2,"height":1,"hotX":1,"hotY":0,"rgba":"/wAA/wAA/4A="}"""
        val read = (event("""{"e":"message","message":$shape}""") as Event.CursorShape).shape
        assertArrayEquals(intArrayOf(0xffff0000.toInt(), 0x800000ff.toInt()), read.colors)
        assertEquals(1, read.hotX)
    }

    @Test
    fun whatIsNewOrDamagedIsIgnored() {
        for (json in listOf(
            "", "[]", "{}", """{"e":"smell","of":"coffee"}""", """{"e":"link","state":"sleeping"}""",
            """{"e":"message","message":{"t":"teleport"}}""", """{"e":"message","message":{"t":"helper","state":"asleep"}}""",
            """{"e":"message","message":{"t":"picture","width":0,"height":5}}""",
            """{"e":"message","message":{"t":"cursorShape","width":9999,"height":9,"hotX":0,"hotY":0,"rgba":"AAAA"}}""",
            """{"e":"message","message":{"t":"cursorShape","width":1,"height":1,"hotX":0,"hotY":0,"rgba":"??"}}""",
        )) assertNull(json, event(json))
        // A reason from a newer version still ends the connection.
        assertEquals(Event.Link(LinkState.Ended, Why.Unreachable), event("""{"e":"link","state":"ended","why":"tired"}"""))
        assertEquals(Event.Changed("ab", Problem.Failed), event("""{"e":"changed","id":"ab","problem":"tired"}"""))
    }

    @Test
    fun theAccountIsRead() {
        assertEquals(
            Event.Account(AccountState.Out, null, Problem.Removed, "Phone", emptyList()),
            event("""{"e":"account","state":"out","email":null,"problem":"removed","name":"Phone","devices":[]}"""),
        )
        val pc = """{"id":"a","name":"Büro","platform":"windows","used":9,"here":"off"}"""
        val phone = """{"id":"b","name":"Old phone","platform":"android","used":null,"here":null}"""
        assertEquals(
            Event.Account(
                AccountState.In, "ann@example.com", null, "Phone",
                listOf(Device("a", "Büro", true, 9, Here.Off), Device("b", "Old phone", false, null, null)),
            ),
            // The list needs a key for each row, so the same device must not come twice.
            event("""{"e":"account","state":"in","email":"ann@example.com","problem":null,"name":"Phone","devices":[$pc,$phone,$pc]}"""),
        )
    }

    @Test
    fun whatAPcSaidLastIsRead() {
        fun account(pc: String, more: String = "") = event(
            """{"e":"account","state":"in","email":null,"problem":null,"name":"Phone","devices":[{"id":"a","name":"PC","platform":"windows",$pc}]$more}""",
        ) as Event.Account
        fun pc(more: String) = account(""""used":null,"here":null$more""").devices.single()
        val old = pc(""","last":{"here":"off","at":1798400000},"seen":1798390000""")
        assertEquals(Last(Here.Off, 1798400000), old.last)
        assertEquals(1798390000L, old.seen)
        assertNull("it is not what the PC says now", old.here)
        for (nothing in listOf("", ""","last":null,"seen":null""", ""","last":"yes","seen":"soon"""", ""","last":{"here":"yes"},"seen":-5""", ""","last":{"here":"yes","at":9000000000000000},"seen":9223372036854775807""", ""","last":{"here":"maybe","at":7}""")) {
            assertNull(nothing, pc(nothing).last)
            assertNull(nothing, pc(nothing).seen)
        }
        assertEquals(true, account(""""used":3,"here":"yes"""", ""","asking":true""").asking)
        assertEquals(false, account(""""used":3,"here":"yes"""").asking)
    }
}
