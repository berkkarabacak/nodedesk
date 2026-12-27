package dev.nodedesk.app

import org.json.JSONArray
import org.json.JSONObject
import java.util.Base64

// The messages of crates/wire and the events of crates/viewer, as far as the app uses them.

/** Positions on the PC's screen go from 0 to this in both directions. */
const val EDGE = 65535

/** The PC ignores longer clipboard text. Counted in bytes of UTF-8. */
const val MAX_CLIPBOARD = 256 * 1024

enum class Button { Left, Middle, Right }

/** One action of the person. */
sealed interface Input {
    data class Move(val x: Int, val y: Int) : Input
    data class Nudge(val dx: Int, val dy: Int) : Input
    data class Press(val button: Button, val down: Boolean) : Input

    /** 120 is one notch. Positive values scroll up and to the right. */
    data class Wheel(val dx: Int, val dy: Int) : Input
    data class Key(val vk: Int, val down: Boolean) : Input
    data class Text(val text: String) : Input
    data object Release : Input
}

private fun input(kind: String, vararg fields: Pair<String, Any>): String {
    val event = JSONObject().put("k", kind)
    fields.forEach { (name, value) -> event.put(name, value) }
    return JSONObject().put("t", "input").put("event", event).toString()
}

fun Input.json(): String = when (this) {
    is Input.Move -> input("move", "x" to x, "y" to y)
    is Input.Nudge -> input("nudge", "dx" to dx, "dy" to dy)
    is Input.Press -> input("button", "button" to button.name.lowercase(), "down" to down)
    is Input.Wheel -> input("wheel", "dx" to dx, "dy" to dy)
    is Input.Key -> input("key", "vk" to vk, "down" to down)
    is Input.Text -> input("text", "text" to text)
    Input.Release -> input("release")
}

enum class Quality(val wire: String) { Auto("auto"), Saver("saver"), Sharp("sharp") }

object Say {
    private fun message(kind: String, name: String, value: Any) =
        JSONObject().put("t", kind).put(name, value).toString()

    fun pause(on: Boolean) = message("pause", "on", on)
    fun sound(on: Boolean) = message("sound", "on", on)
    fun display(id: Long) = message("display", "id", id)
    fun quality(level: Quality) = message("quality", "level", level.wire)
    fun clipboard(text: String) = message("clipboard", "text", text)

    /** To the helper on the PC: something to do, or an answer. */
    fun tell(text: String) = order("say", text)
    fun goOn() = order("go")
    fun stop() = order("stop")
    private fun order(kind: String, text: String? = null) = message("helper", "order", JSONObject().put("k", kind).put("text", text))
}

enum class AccountState { Out, Opening, In }

/** Why this phone is not signed in, or why Google could not be asked for something. */
enum class Problem { NoInternet, Cancelled, Ended, Removed, Unavailable, NoServices, Full, Failed }

/** Whether a PC can be controlled at the moment. */
enum class Here { Yes, Off, No }

/** Another device of the account. */
data class Device(
    val id: String, val name: String, val pc: Boolean,
    /** When this phone was last connected to it, in seconds since 1970. */
    val used: Long?,
    /** `null` while it is not known. */
    val here: Here?,
)

data class Display(val id: Long, val name: String, val width: Int, val height: Int)

enum class LinkState { Connecting, Connected, Reconnecting, Ended }

enum class Why { Closed, Unreachable, NoInternet, Removed, OldVersion, Off, Replaced, EndedThere }

enum class ScreenState { Shown, Locked, Off }

/** In which direction files go: to the PC, or from there. */
enum class Job { Send, Save }

enum class Going { Moving, Done, Failed }

/** Why files did not arrive. */
enum class Trouble { Cancelled, Full, Gone, Changed, Lost, Failed }

data class Listed(val name: String, val size: Long)

/** What the helper does: the AI on the PC that the person can tell what to do. */
enum class HelperState { Off, Ready, Working, Paused }

/** Who says a line of the conversation with the helper. A step is what it does at the moment. */
enum class Who { Person, Helper, Step, Problem }

/** What the pointer looks like, in pixels of the PC's screen. */
class Shape(val width: Int, val height: Int, val hotX: Int, val hotY: Int, val colors: IntArray)

sealed interface Event {
    /** The Google account that this phone is signed in to, and the other devices in it, last used first. */
    data class Account(
        val state: AccountState, val email: String?, val problem: Problem?,
        /** What the others call this phone. */
        val name: String,
        val devices: List<Device>,
    ) : Event

    /** The answer to a new name or to removing a device. */
    data class Changed(val id: String, val problem: Problem?) : Event
    data class Link(val state: LinkState, val why: Why?) : Event
    data class Stats(val ms: Int) : Event
    /**
     * `files`: the PC knows what to do with files. `microphone`: its programs can hear the one of this phone. `null`
     * if that is not said here.
     */
    data class Displays(
        val displays: List<Display>, val display: Long, val files: Boolean? = null, val microphone: Boolean? = null,
    ) : Event

    /** The programs on the PC hear this phone now, or they do not although nobody here turned the microphone off. */
    data class Microphone(val on: Boolean) : Event
    data class Picture(val width: Int, val height: Int) : Event
    data class Screen(val state: ScreenState) : Event

    /** A tap or a key was kept away by a program that runs as administrator. [all]: nothing arrives, wherever it goes. */
    data class Admin(val all: Boolean) : Event
    data class Cursor(val x: Int, val y: Int, val shown: Boolean) : Event
    data class CursorShape(val shape: Shape) : Event
    data class Clipboard(val text: String) : Event

    /** Somebody copied files on the PC. There are none in it when something else was copied since. */
    data class Offer(
        val id: Int, val files: List<Listed>,
        /** Folders were copied too. */
        val folders: Boolean,
        /** There were too many. */
        val more: Boolean,
    ) : Event

    /** A PC that never says this has no helper. */
    data class Helper(val state: HelperState) : Event

    /** With [first], nothing that was said before counts any more. */
    data class HelperLine(val first: Boolean, val who: Who, val text: String) : Event

    /** How far the files are that somebody chose at once. */
    data class Files(
        val job: Job, val state: Going,
        /** The present one, the one that failed, or the last one. */
        val name: String,
        val nth: Int, val count: Int,
        /** Of all together. */
        val bytes: Long, val size: Long,
        val why: Trouble?,
    ) : Event
}

/** `null` for everything this version does not know. */
fun event(json: String): Event? = runCatching { event(JSONObject(json)) }.getOrNull()

private fun event(it: JSONObject): Event? = when (it.getString("e")) {
    "account" -> named<AccountState>(it.getString("state"))?.let { state ->
        val list = it.getJSONArray("devices")
        val devices = (0 until list.length()).map { n -> device(list.getJSONObject(n)) }.distinctBy { it.id }
        Event.Account(state, it.text("email"), problem(it), it.getString("name"), devices)
    }
    "changed" -> Event.Changed(it.getString("id"), problem(it))
    "link" -> named<LinkState>(it.getString("state"))?.let { state ->
        // A reason that only a newer version knows still ends the connection.
        Event.Link(state, if (state == LinkState.Ended) named<Why>(it.optString("why")) ?: Why.Unreachable else null)
    }
    "stats" -> Event.Stats(it.getInt("ms"))
    "message" -> message(it.getJSONObject("message"))
    "files" -> files(it)
    else -> null
}

private fun JSONObject.text(name: String) = if (isNull(name)) null else getString(name)

private fun problem(it: JSONObject) = it.text("problem")?.let { named<Problem>(it) ?: Problem.Failed }

private fun device(it: JSONObject) = Device(
    it.getString("id"), it.getString("name"), it.getString("platform") == "windows",
    if (it.isNull("used")) null else it.getLong("used"), it.text("here")?.let { named<Here>(it) },
)

private fun message(it: JSONObject): Event? = when (it.getString("t")) {
    "welcome" -> Event.Displays(displays(it.getJSONArray("displays")), it.getLong("display"), it.optBoolean("files"), it.optBoolean("microphone"))
    "microphone" -> Event.Microphone(it.getBoolean("on"))
    "displays" -> Event.Displays(displays(it.getJSONArray("displays")), it.getLong("display"))
    "files" -> {
        val list = it.getJSONArray("files")
        val files = (0 until list.length()).map { n -> list.getJSONObject(n) }.map { one -> Listed(one.getString("name"), one.getLong("size")) }
        Event.Offer(it.getLong("offer").toInt(), files, it.optBoolean("folders"), it.optBoolean("more"))
    }
    "picture" -> Event.Picture(it.getInt("width"), it.getInt("height")).takeIf { p -> p.width > 0 && p.height > 0 }
    "screen" -> named<ScreenState>(it.getString("state"))?.let(Event::Screen)
    "admin" -> Event.Admin(it.optBoolean("all"))
    "cursor" -> Event.Cursor(it.getInt("x"), it.getInt("y"), it.getBoolean("shown"))
    "cursorShape" -> shape(it)?.let(Event::CursorShape)
    "clipboard" -> Event.Clipboard(it.getString("text"))
    "helper" -> named<HelperState>(it.getString("state"))?.let(Event::Helper)
    "helperLine" -> Event.HelperLine(it.optBoolean("first"), named<Who>(it.optString("who")) ?: Who.Helper, it.getString("text"))
    else -> null
}

private fun files(it: JSONObject): Event? {
    val job = named<Job>(it.getString("job")) ?: return null
    val state = named<Going>(it.getString("state")) ?: return null
    val why = if (state == Going.Failed) named<Trouble>(it.optString("why")) ?: Trouble.Failed else null
    return Event.Files(job, state, it.getString("name"), it.getInt("nth"), it.getInt("count"), it.getLong("bytes"), it.getLong("size"), why)
}

/** The wire writes the names of these enums in camelCase. */
private inline fun <reified T : Enum<T>> named(name: String): T? =
    enumValues<T>().find { it.name.equals(name, ignoreCase = true) }

private fun displays(list: JSONArray) = (0 until list.length()).map { n ->
    val it = list.getJSONObject(n)
    Display(it.getLong("id"), it.getString("name"), it.getInt("width"), it.getInt("height"))
}

private fun shape(it: JSONObject): Shape? {
    val width = it.getInt("width")
    val height = it.getInt("height")
    val rgba = Base64.getDecoder().decode(it.getString("rgba"))
    if (width !in 1..1024 || height !in 1..1024 || rgba.size != width * height * 4) return null
    val colors = IntArray(width * height) { n ->
        val byte = { i: Int -> rgba[n * 4 + i].toInt() and 0xff }
        (byte(3) shl 24) or (byte(0) shl 16) or (byte(1) shl 8) or byte(2)
    }
    return Shape(width, height, it.getInt("hotX"), it.getInt("hotY"), colors)
}
