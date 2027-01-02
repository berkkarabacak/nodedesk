package dev.nodedesk.app

import org.json.JSONArray
import org.json.JSONObject
import java.util.Base64
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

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

/** How far the virtual microphone of a PC is. [Restart]: it is there after the next start of Windows. */
enum class Cable { Working, Ready, Restart, Refused, Failed }

/** The place for the picture on this phone in its pixels, and how many of them are in an inch. */
data class Space(val width: Int, val height: Int, val dots: Int) {
    /** The phone was only turned, or a bar came or went. Another screen of a foldable phone is something else. */
    fun like(other: Space): Boolean {
        fun near(a: Int, b: Int) = abs(a - b) * 6 < max(a, b)
        return near(max(width, height), max(other.width, other.height)) && near(min(width, height), min(other.width, other.height))
    }
}

/** How many dots an inch of the phone really has. A few phones say nonsense there, so [usual] is what Android itself goes by. */
fun dots(real: Float, usual: Int) = if (real > usual * 0.6f && real < usual * 1.7f) real.roundToInt() else usual

/** A size that a screen of the PC can have. */
data class Size(val width: Int, val height: Int)

object Say {
    private fun message(kind: String, name: String, value: Any) =
        JSONObject().put("t", kind).put(name, value).toString()

    fun pause(on: Boolean) = message("pause", "on", on)
    fun sound(on: Boolean) = message("sound", "on", on)

    /** The loudspeakers of the PC are off while this phone is connected. */
    fun quiet(on: Boolean) = message("quiet", "on", on)

    /** The screens of the PC are black while this phone is connected. */
    fun dark(on: Boolean) = message("dark", "on", on)

    /** The screen of the PC gets a size and letters that suit this [room], or what the person has chosen of them. */
    fun fit(room: Space, size: Size? = null, scale: Int? = null, unseen: Boolean = false): String {
        val json = JSONObject().put("t", "fit").put("on", true).put("width", room.width).put("height", room.height).put("dots", room.dots)
        if (size != null) json.put("size", JSONArray(listOf(size.width, size.height)))
        if (scale != null) json.put("scale", scale)
        if (unseen) json.put("unseen", true)
        return json.toString()
    }

    /** It gets its own ones back. */
    fun unfit() = message("fit", "on", false)

    /** The PC says which devices for sound it uses and how loud they are, until it gets the opposite. */
    fun check(on: Boolean) = message("check", "on", on)
    fun chime() = JSONObject().put("t", "chime").toString()

    /** The PC gets a virtual microphone. Windows may ask the person there first. */
    fun cable() = JSONObject().put("t", "cable").toString()
    fun display(id: Long) = message("display", "id", id)
    fun quality(level: Quality) = message("quality", "level", level.wire)
    fun clipboard(text: String) = message("clipboard", "text", text)

    /** Whether the PC should say when a tap went into a field for text. */
    fun fields(on: Boolean) = message("fields", "on", on)

    /** To the helper on the PC: something to do, or an answer. */
    fun tell(text: String) = order("say", text)
    fun goOn() = order("go")
    fun stop() = order("stop")
    private fun order(kind: String, text: String? = null) = message("helper", "order", JSONObject().put("k", kind).put("text", text))
}

enum class AccountState { Out, Opening, In }

/** Why this phone is not signed in, or why Google could not be asked for something. */
enum class Problem { NoInternet, Cancelled, Ended, Removed, Unavailable, NoServices, Full, Leaving, Failed }

/** Whether a PC can be controlled at the moment. */
enum class Here { Yes, Off, No }

/** What a PC answered, and when, in seconds since 1970. */
data class Last(val here: Here, val at: Long)

/** Another device of the account. */
data class Device(
    val id: String, val name: String, val pc: Boolean,
    /** When this phone was last connected to it, in seconds since 1970. */
    val used: Long?,
    /** `null` while it is not known. */
    val here: Here?,
    /** The newest answer that is sure. It may be days old, so it never counts as [here]. */
    val last: Last? = null,
    /** When it could last be reached, in seconds since 1970. */
    val seen: Long? = null,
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

/** What happens with files that go to a PC without its screen. */
enum class Phase { Waiting, Looking, Checking, Moving, Reading }

/** What files wait for. [Far]: for a direct way. [Paused]: for the person. */
enum class Holds { Away, NoInternet, Off, Older, Far, Paused }

enum class End { Done, Failed, Cancelled }

/** What the engine says about newer versions. */
enum class Tidings { None, TooNew, There, Moving, Checking, Ready, Failed }

/** Why files did not get there without the screen of the PC. */
enum class Reason { Cancelled, Full, Gone, Changed, InUse, Denied, Long, Many, Folders, Failed, Removed, Late, Closed }

/** The device at the other end, with the name that it has on the list. */
data class Goal(val id: String, val name: String)

/** Files that were chosen together and are on their way. */
data class Giving(
    val id: String, val to: Goal, val step: Phase,
    /** `null` also for those that wait for others before them. */
    val why: Holds?,
    /** `null` if there are several. */
    val name: String?,
    val files: Int, val nth: Int, val bytes: Long, val size: Long,
    /** So many seconds are left, as far as somebody can know that. */
    val left: Long?,
    val direct: Boolean?,
    /** False if they come to this phone, from [to]. */
    val out: Boolean = true,
)

/** Files that were chosen together and are not on their way any more. */
data class Given(
    val id: String, val to: Goal,
    /** In seconds since 1970. */
    val at: Long,
    val end: End,
    /** For [End.Cancelled]: `null` if that was here, [Reason.Cancelled] if it was on the PC. */
    val why: Reason?,
    val name: String?, val files: Int, val size: Long,
    /** So many did not arrive, and the first of them. */
    val failed: Int, val first: Missing?,
    /** So many links to other folders were left out. */
    val links: Int,
    val again: Boolean,
    /** So many were read again on the PC after they had arrived, and are the same. */
    val same: Int = 0,
    val out: Boolean = true,
) {
    /** Something did not arrive. */
    val bad get() = end == End.Failed || end == End.Done && failed > 0
}

data class Missing(val name: String, val why: Reason)

data class Listed(val name: String, val size: Long)

/** What the helper does: the AI on the PC that the person can tell what to do. */
enum class HelperState { Off, Ready, Working, Paused }

/** Who says a line of the conversation with the helper. A step is what it does at the moment. */
enum class Who { Person, Helper, Step, Problem }

/** A part of the PC's screen, 0 to [EDGE] in both directions. */
data class Area(val left: Int, val top: Int, val right: Int, val bottom: Int)

/** What the pointer looks like, in pixels of the PC's screen. */
class Shape(val width: Int, val height: Int, val hotX: Int, val hotY: Int, val colors: IntArray)

sealed interface Event {
    /** The Google account that this phone is signed in to, and the other devices in it, last used first. */
    data class Account(
        val state: AccountState, val email: String?, val problem: Problem?,
        /** What the others call this phone. */
        val name: String,
        val devices: List<Device>,
        /** The person has just opened or refreshed the list, and not every PC has answered yet. */
        val asking: Boolean = false,
    ) : Event

    /** [Engine.settings] says something else now. */
    data object Settings : Event

    /** The answer to a new name or to removing a device. */
    data class Changed(val id: String, val problem: Problem?) : Event
    data class Link(val state: LinkState, val why: Why?) : Event
    data class Stats(val ms: Int, val road: Road?) : Event
    /**
     * `files`: the PC knows what to do with files. `microphone`: its programs can hear the one of this phone. `door`:
     * files can also come without the screen. `copied`: it takes pictures onto its clipboard. `dark`: it can make its
     * screens black. `null` if that is not said here.
     */
    data class Displays(
        val displays: List<Display>, val display: Long, val files: Boolean? = null, val microphone: Boolean? = null,
        val door: Boolean? = null, val copied: Boolean? = null, val dark: Boolean? = null,
        val check: Boolean? = null,
        /** It has no virtual microphone, but can get one, see [Say.cable]. */
        val cable: Boolean? = null,
        /** The languages that it can turn into text, with two letters each. */
        val speech: List<String>? = null,
        /** Its screen can take another size, see [Say.fit]. */
        val fit: Boolean? = null,
    ) : Event

    /** How far its virtual microphone is. */
    data class Cabling(val state: Cable) : Event

    /**
     * What the PC has understood since [Engine.dictate] with this [turn]. It takes the place of the text before that was
     * not [sure]. [end]: nothing more comes.
     */
    data class Speech(val turn: Int, val text: String, val sure: Boolean, val end: Boolean) : Event

    /** The loudspeaker and the microphone that programs on the PC use, as Windows calls them. */
    data class Devices(val speaker: String?, val microphone: String?) : Event

    /** How loud both are, from 0 to 100. */
    data class Levels(val speaker: Int, val microphone: Int) : Event

    /** The programs on the PC hear this phone now, or they do not although nobody here turned the microphone off. */
    data class Microphone(val on: Boolean) : Event

    /** The PC does not answer and may be asleep. Everybody near it is asked to wake it now. */
    data object Waking : Event

    /** The screens of the PC are black now, or they are not, although somebody wanted that. */
    data class Dark(val on: Boolean) : Event

    /**
     * The screen of the PC has this [size] now, with letters of [scale] percent, and it could have [sizes] and [scales].
     * Not [on]: it is as always. [taken]: it has the size for another device.
     */
    data class Fit(
        val on: Boolean, val taken: Boolean = false, val size: Size? = null, val scale: Int = 0,
        val sizes: List<Size> = emptyList(), val scales: List<Int> = emptyList(),
    ) : Event
    data class Picture(val width: Int, val height: Int) : Event
    data class Screen(val state: ScreenState) : Event

    /** A tap or a key was kept away by a program that runs as administrator. [all]: nothing arrives, wherever it goes. */
    data class Admin(val all: Boolean) : Event
    data class Cursor(val x: Int, val y: Int, val shown: Boolean) : Event
    data class CursorShape(val shape: Shape) : Event
    data class Clipboard(val text: String) : Event

    /** The PC shares its clipboard, or somebody has turned that off there. It does until it says something else. */
    data class Share(val on: Boolean) : Event

    /** The picture that went to the PC last can be pasted there now, or it did not get there. */
    data class Copied(val there: Boolean) : Event

    /** The last tap went into a field for text. `null`: the PC does not know where exactly the field is. */
    data class Field(val area: Area?) : Event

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

    /** All files that go to PCs without their screen, those that did, newest first, and the PCs that are too old for it. */
    data class Post(val jobs: List<Giving> = emptyList(), val past: List<Given> = emptyList(), val older: Set<String> = emptySet()) : Event

    /**
     * About newer versions of this app. [size] is 0 if nobody knows it. [loading]: it failed while the file was loaded,
     * not while NodeDesk was looking.
     */
    data class News(
        val state: Tidings, val version: String = "", val size: Long = 0, val bytes: Long = 0,
        /** Where the complete file is. */
        val file: String = "",
        val fault: Fault = Fault.Failed, val loading: Boolean = false,
    ) : Event
}

/** `null` for everything this version does not know. */
fun event(json: String): Event? = told(json)?.event

/** An event, and the PC that it is about if it is about one that is open. */
class Told(val event: Event, val pc: String?)

fun told(json: String): Told? = runCatching { JSONObject(json).let { all -> event(all)?.let { Told(it, all.text("pc")) } } }.getOrNull()

private fun event(it: JSONObject): Event? = when (it.getString("e")) {
    "account" -> named<AccountState>(it.getString("state"))?.let { state ->
        val list = it.getJSONArray("devices")
        val devices = (0 until list.length()).map { n -> device(list.getJSONObject(n)) }.distinctBy { it.id }
        Event.Account(state, it.text("email"), problem(it), it.getString("name"), devices, it.optBoolean("asking"))
    }
    "settings" -> Event.Settings
    "changed" -> Event.Changed(it.getString("id"), problem(it))
    "link" -> named<LinkState>(it.getString("state"))?.let { state ->
        // A reason that only a newer version knows still ends the connection.
        Event.Link(state, if (state == LinkState.Ended) named<Why>(it.optString("why")) ?: Why.Unreachable else null)
    }
    "waking" -> Event.Waking
    "stats" -> Event.Stats(it.getInt("ms"), road(it.getBoolean("direct"), it.optString("detour")))
    "message" -> message(it.getJSONObject("message"))
    "files" -> files(it)
    "copied" -> Event.Copied(it.getBoolean("there"))
    "post" -> Event.Post(it.each("jobs", ::giving), it.each("past", ::given), words(it.optJSONArray("older")))
    "news" -> named<Tidings>(it.getString("state"))?.let { state -> news(it, state) }
    else -> null
}

private fun news(it: JSONObject, state: Tidings): Event? {
    if (state == Tidings.None) return Event.News(state)
    if (state == Tidings.Failed) return Event.News(state, fault = FAULTS[it.optString("why")] ?: Fault.Failed, loading = it.optBoolean("loading"))
    val file = if (state == Tidings.Ready) it.getString("file") else ""
    return Event.News(state, it.getString("version"), it.optLong("size").coerceAtLeast(0), it.optLong("bytes").coerceAtLeast(0), file)
}

private val FAULTS = mapOf("noInternet" to Fault.NoInternet, "full" to Fault.NoRoom, "gone" to Fault.Gone, "wrong" to Fault.Wrong)

private fun words(all: JSONArray?) = (0 until (all?.length() ?: 0)).mapNotNull { n -> all?.optString(n) }.toSet()

/** What is damaged, or known only to a newer version, must not cost the person the rest. */
private fun <T : Any> JSONObject.each(name: String, read: (JSONObject) -> T?): List<T> {
    val all = optJSONArray(name) ?: return emptyList()
    return (0 until all.length()).mapNotNull { n -> runCatching { read(all.getJSONObject(n)) }.getOrNull() }
}

private fun giving(it: JSONObject): Giving? {
    return Giving(
        it.getString("id"), goal(it), named<Phase>(it.getString("state")) ?: return null, it.text("why")?.let { why -> named<Holds>(why) ?: Holds.Away },
        it.text("name"), it.getInt("files"), it.optInt("nth"), it.optLong("bytes"), it.optLong("size"),
        if (it.isNull("left")) null else it.getLong("left"), if (it.isNull("direct")) null else it.getBoolean("direct"), it.getBoolean("out"),
    )
}

private fun given(it: JSONObject): Given? {
    return Given(
        it.getString("id"), goal(it), it.time("at") ?: return null, named<End>(it.getString("state")) ?: return null, reason(it),
        it.text("name"), it.getInt("files"), it.optLong("size"), it.optInt("failed"),
        it.optJSONObject("first")?.let { first -> Missing(first.getString("name"), reason(first) ?: Reason.Failed) }, it.optInt("left"), it.optBoolean("again"), it.optInt("same"),
        it.getBoolean("out"),
    )
}

private fun goal(it: JSONObject) = it.getJSONObject("with").let { with -> Goal(with.getString("id"), with.getString("name")) }

private fun reason(it: JSONObject) = it.text("why")?.let { why -> named<Reason>(why) ?: Reason.Failed }

private fun JSONObject.text(name: String) = if (isNull(name)) null else getString(name)

private fun problem(it: JSONObject) = it.text("problem")?.let { named<Problem>(it) ?: Problem.Failed }

private fun device(it: JSONObject) = Device(
    it.getString("id"), it.getString("name"), it.getString("platform") == "windows",
    it.time("used"), it.text("here")?.let { named<Here>(it) }, it.optJSONObject("last")?.let(::last), it.time("seen"),
)

private fun last(it: JSONObject): Last? {
    val here = named<Here>(it.optString("here")) ?: return null
    return Last(here, it.time("at") ?: return null)
}

/** The year 2106. No calendar has a day for the largest numbers, and asking for it would stop the app. */
private const val LAST_TIME = 0xFFFF_FFFFL

/** What is missing or damaged is not known. It must not cost the person the whole list. */
private fun JSONObject.time(name: String) = if (isNull(name)) null else optLong(name, -1).takeIf { it in 0..LAST_TIME }

private fun message(it: JSONObject): Event? = when (it.getString("t")) {
    "welcome" -> Event.Displays(displays(it.getJSONArray("displays")), it.getLong("display"), it.optBoolean("files"), it.optBoolean("microphone"), it.optBoolean("door"), it.optBoolean("copied"), it.optBoolean("dark"), it.optBoolean("check"),
        it.optBoolean("cable"), it.optJSONArray("speech")?.let { all -> List(all.length()) { n -> all.getString(n) } }.orEmpty(), it.optBoolean("fit"))
    "cable" -> Event.Cabling(Cable.entries.find { one -> one.name.lowercase() == it.getString("state") } ?: Cable.Failed)
    "speech" -> Event.Speech(it.getInt("turn"), it.optString("text"), it.optBoolean("sure"), it.optBoolean("end"))
    "microphone" -> Event.Microphone(it.getBoolean("on"))
    "dark" -> Event.Dark(it.getBoolean("on"))
    "fit" -> Event.Fit(
        it.getBoolean("on"), it.optBoolean("taken"), it.optJSONArray("size")?.let(::size), it.optInt("scale"),
        it.optJSONArray("sizes")?.let { all -> List(all.length()) { n -> size(all.getJSONArray(n)) } }.orEmpty(),
        it.optJSONArray("scales")?.let { all -> List(all.length()) { n -> all.getInt(n) } }.orEmpty(),
    )
    "devices" -> Event.Devices(used(it.optJSONArray("speakers")), used(it.optJSONArray("microphones")))
    "levels" -> Event.Levels(it.getInt("speaker").coerceIn(0, 100), it.getInt("microphone").coerceIn(0, 100))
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
    "share" -> Event.Share(it.getBoolean("on"))
    "field" -> Event.Field(it.optJSONObject("area")?.let(::area))
    "helper" -> named<HelperState>(it.getString("state"))?.let(Event::Helper)
    "helperLine" -> Event.HelperLine(it.optBoolean("first"), named<Who>(it.optString("who")) ?: Who.Helper, it.getString("text"))
    else -> null
}

/** `null` for one that is damaged or has no size. */
private fun area(it: JSONObject): Area? {
    val sides = listOf("left", "top", "right", "bottom").map { name -> it.optInt(name, -1) }
    if (sides.any { side -> side !in 0..EDGE }) return null
    val (left, top, right, bottom) = sides
    return Area(left, top, right, bottom).takeIf { left < right && top < bottom }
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

private fun size(it: JSONArray) = Size(it.getInt(0), it.getInt(1))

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

private fun used(devices: JSONArray?): String? =
    (0 until (devices?.length() ?: 0)).map { devices!!.getJSONObject(it) }.find { it.optBoolean("used") }?.getString("name")
