package dev.nodedesk.app

import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class WireTest {
    @Test
    fun aMissingLibraryIsNoticedWithoutACrash() {
        // It is made for phones, so it is not on the PC that runs the tests.
        assertFalse(Core.ready)
    }

    /** The order of the fields does not matter. */
    private fun fields(it: Any): Any = if (it is JSONObject) it.keys().asSequence().associateWith { key -> fields(it[key]) } else it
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
        assertJson("""{"t":"display","id":4294967295}""", Say.display(4294967295))
        assertJson("""{"t":"quality","level":"saver"}""", Say.quality(Quality.Saver))
        assertJson("""{"t":"clipboard","text":"a\nb"}""", Say.clipboard("a\nb"))
        assertJson("""{"t":"helper","order":{"k":"say","text":"Open \"Mail\""}}""", Say.tell("Open \"Mail\""))
        assertJson("""{"t":"helper","order":{"k":"go"}}""", Say.goOn())
        assertJson("""{"t":"helper","order":{"k":"stop"}}""", Say.stop())
    }

    @Test
    fun eventsAreRead() {
        assertEquals(Event.Changed("ab", null), event("""{"e":"changed","id":"ab","problem":null}"""))
        assertEquals(Event.Changed("ab", Problem.NoInternet), event("""{"e":"changed","id":"ab","problem":"noInternet"}"""))
        assertEquals(Event.Link(LinkState.Reconnecting, null), event("""{"e":"link","state":"reconnecting"}"""))
        assertEquals(Event.Link(LinkState.Ended, Why.EndedThere), event("""{"e":"link","state":"ended","why":"endedThere"}"""))
        assertEquals(Event.Stats(35), event("""{"e":"stats","fps":30,"ms":35,"direct":true,"kbps":4000}"""))
        val one = """[{"id":1,"name":"Built-in","width":2880,"height":1800,"primary":true}]"""
        val displays = Event.Displays(listOf(Display(1, "Built-in", 2880, 1800)), 1)
        fun said(message: String) = event("""{"e":"message","message":$message}""")
        assertEquals(displays.copy(files = false, microphone = false), said("""{"t":"welcome","version":1,"name":"PC","displays":$one,"display":1}"""))
        assertEquals(displays.copy(files = true, microphone = true), said("""{"t":"welcome","displays":$one,"display":1,"files":true,"microphone":true}"""))
        assertEquals(Event.Microphone(true), said("""{"t":"microphone","on":true}"""))
        assertEquals(displays, said("""{"t":"displays","displays":$one,"display":1}"""))
        assertEquals(Event.Picture(1920, 1200), said("""{"t":"picture","width":1920,"height":1200}"""))
        assertEquals(Event.Screen(ScreenState.Locked), said("""{"t":"screen","state":"locked"}"""))
        assertEquals(Event.Admin(false), said("""{"t":"admin","all":false}"""))
        assertEquals(Event.Admin(true), said("""{"t":"admin","all":true}"""))
        assertEquals(Event.Cursor(7, 9, true), said("""{"t":"cursor","x":7,"y":9,"shown":true}"""))
        assertEquals(Event.Clipboard("hi"), said("""{"t":"clipboard","text":"hi"}"""))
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
}
