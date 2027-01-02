package dev.nodedesk.app

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import org.json.JSONObject
import kotlin.math.roundToLong
import kotlin.reflect.KProperty

/** Whether the picture turns with the phone. */
enum class Turning { Phone, Upright, Lying }

/** When the screen of a PC takes the shape of this phone. `Unseen`: only the virtual one, with the lid closed. */
enum class Suits { Unseen, Always, Never }

/** Whether the pages are dark. The page of a PC always is. */
enum class Shade { Dark, Light, Phone }

/** The longer side of the pointer, in dp. */
enum class PointerSize(val dp: Float) { Small(16f), Medium(24f), Large(36f) }

/** The round button, in dp. */
enum class ButtonSize(val dp: Int) { Small(44), Medium(52), Large(64) }

val SPEEDS = 0.5f..3f
val HOLDS = 0.25f..1.5f
val SLIPS = 4f..24f
val THROUGH = 0f..1f

/** What everything begins with that says what was explained already. That is no choice, so it is never put back. */
private const val KNOWS = "knows."

/** This phone knows the settings of the others. */
private const val JOINED = "joined"

/**
 * What is the same on all phones of the person. The rest is about this phone: its microphone and loudspeaker, its lock, its
 * clipboard, and where the round button has room. Whoever got into the account could change what is here, so nothing may be
 * in it that protects a phone.
 */
private val SHARED = setOf(
    "touchpad", "pointerSpeed", "faster", "pointerSize", "hold", "slip", "scrollSpeed", "scrollReversed", "touchActions", "padActions",
    "vibration", "quality", "thrifty", "fills", "turning", "awake", "opens", "keyboard", "through", "alphabet", "extraKeys",
    "tools", "shortcuts", "buttonSize", "buttonRight", "shade", "wallpaper",
)

/** The names of choices that are not saved any more. */
private const val ONCE_HELD = "microphoneHeld"
private const val ONCE_FITS = "fits"

/**
 * What the person chose and what was explained already. It is the same after a restart: every new value is saved at
 * once. [usualHold] is how long a finger rests everywhere else on this phone, in seconds.
 */
class Choices(private val saved: SharedPreferences, usualHold: Float = 0.4f) {
    private val all = mutableListOf<Kept<*>>()

    /** Hears of every change that also counts on the other phones of the person: its name there and the value, or `null` if it was put back. */
    var tell: (Map<String, Any?>) -> Unit = {}

    /**
     * One choice. What is saved but makes no sense counts as not chosen. It is saved as [show] says, which is a truth value,
     * a Float, a text or nothing, and [read] understands that again.
     */
    private inner class Kept<T>(private val name: String, private val start: T, private val read: (Any) -> T?, private val show: (T) -> Any?) {
        var now by mutableStateOf(if (saved.contains(name)) saved.all[name]?.let(::understood) ?: start else start)

        /** What it is called in the account of the person. `null`: it is only about this phone. */
        val shared = if (name == "mine") name else "phone.$name".takeIf { name in SHARED }

        init {
            all += this
        }

        private fun understood(value: Any) = runCatching { read(value) }.getOrNull()

        operator fun getValue(owner: Any?, property: KProperty<*>) = now
        operator fun setValue(owner: Any?, property: KProperty<*>, value: T) {
            now = value
            saved.edit { save(this) }
            if (shared != null) tell(mapOf(shared to show(value)))
        }

        fun save(editor: SharedPreferences.Editor) {
            when (val value = show(now)) {
                is Boolean -> editor.putBoolean(name, value)
                is Float -> editor.putFloat(name, value)
                else -> editor.putString(name, value as String?)
            }
        }

        fun back(editor: SharedPreferences.Editor) {
            now = start
            editor.remove(name)
        }

        /** What the person has chosen here, or `null`. */
        val chosen get() = if (saved.contains(name)) show(now) else null

        /** Another phone says so. What only a newer version understands changes nothing. */
        fun take(value: Any, editor: SharedPreferences.Editor) {
            if (value == JSONObject.NULL) return back(editor)
            now = understood(value) ?: return
            save(editor)
        }
    }

    private fun flag(name: String, start: Boolean) = Kept(name, start, { it as? Boolean }, { it })

    private fun number(name: String, start: Float, range: ClosedFloatingPointRange<Float>) =
        Kept(name, start, { (it as? Number)?.toFloat()?.takeIf { value -> value in range } }, { it })

    private inline fun <reified T : Enum<T>> one(name: String, start: T, crossinline called: (T) -> String = { it.name }) =
        Kept(name, start, { enumValues<T>().find { one -> called(one) == it } }, { called(it) })

    private fun <T> words(name: String, start: T, read: (String) -> T?, show: (T) -> String) = Kept(name, start, { (it as? String)?.let(read) }, show)

    /** Names that this version does not know are skipped. */
    private inline fun <reified T : Enum<T>> some(name: String, start: List<T>) = words(
        name, start, { it.split(',').mapNotNull { word -> enumValues<T>().find { one -> one.name == word } }.distinct() },
        { all -> all.joinToString(",") { it.name } },
    )

    // Fingers

    /** On a phone the pointer can be seen, and a finger would hide it. */
    var touchpad by flag("touchpad", true)
    var pointerSpeed by number("pointerSpeed", 1f, SPEEDS)

    /** Fast movements go further. */
    var faster by flag("faster", true)
    var pointerSize by one("pointerSize", PointerSize.Medium)

    /** In seconds. Whoever has chosen the longest time in Android can choose it here again. */
    var hold by number("hold", usualHold, HOLDS)

    /** How far a finger may slip, in dp. */
    var slip by number("slip", Feel().slip, SLIPS)
    var scrollSpeed by number("scrollSpeed", 1f, SPEEDS)
    var scrollReversed by flag("scrollReversed", false)

    val feel get() = Feel(pointerSpeed, faster, scrollSpeed, scrollReversed, (hold * 1000).roundToLong(), slip)

    private val own: Kept<List<Mine>> = words("mine", emptyList(), ::mineOf, ::json)

    /** The shortcuts that the person has made. */
    var mine by own
        private set

    /** Adds a new one, or changes the one with its number. Returns it as it is saved now, or `null` if there are too many. */
    fun keep(one: Mine): Mine? {
        if (one.id > 0) return one.also { mine = mine.map { if (it.id == one.id) one else it } }
        if (mine.size >= MOST_MINE) return null
        // What still names one that is gone must not get this one.
        val taken = mine.map { it.saved } + touchActions.values + padActions.values + quick
        return generateSequence(1) { it + 1 }.map { one.copy(id = it) }.first { it.saved !in taken }.also { mine += it }
    }

    /** The PCs of the account. What goes to one that is gone does nothing and is not shown. */
    var pcs by mutableStateOf(emptyList<ToPc>())

    /** Which gestures do this, in one of the two modes or in both. */
    fun gestures(deed: Deed) = Gesture.entries.filter { gesture -> listOf(true, false).any { actions(it)[gesture] == deed } }

    /** This gesture does it in both modes, and no other one does. Without a gesture none does. */
    fun gesture(deed: Deed, now: Gesture?) {
        for (touchpad in listOf(true, false)) {
            for (gesture in Gesture.entries) if (gesture != now && actions(touchpad)[gesture] == deed) action(touchpad, gesture, gesture.first)
            if (now != null) action(touchpad, now, deed)
        }
    }

    /** Whether a gesture or a button is there for it. */
    fun uses(one: Mine) = one in shortcuts || listOf(true, false).any { one in actions(it).values }

    /** A gesture that used it does again what it did at first, and beside the round button its place is gone. */
    fun drop(one: Mine) {
        mine = mine.filter { it.id != one.id }
    }

    /** What gestures do that the person has changed, such as `Hold=Keyboard`. What this version does not know counts as not changed. */
    private val touching = changes("touchActions")
    private val padding = changes("padActions")
    private var touchActions by touching
    private var padActions by padding

    private fun changes(name: String): Kept<Map<Gesture, String>> = words(name, emptyMap(), ::read) { map ->
        map.entries.joinToString(",") { (gesture, deed) -> "${gesture.name}=$deed" }
    }

    private fun read(text: String): Map<Gesture, String> = text.split(',').mapNotNull { pair ->
        Gesture.entries.find { it.name == pair.substringBefore('=') }?.to(pair.substringAfter('=', ""))
    }.toMap()

    fun actions(touchpad: Boolean): Map<Gesture, Deed> = FIRST + (if (touchpad) padActions else touchActions).mapNotNull { (gesture, name) ->
        (Action.entries + mine + pcs).find { it.saved == name && gesture.takes(it) }?.let { gesture to it }
    }

    fun action(touchpad: Boolean, gesture: Gesture, deed: Deed) {
        // Only what is not as at first is saved. So a better start of a later version counts for the rest.
        val own = (actions(touchpad) + (gesture to deed)).filter { (which, now) -> FIRST[which] != now }.mapValues { it.value.saved }
        if (touchpad) padActions = own else touchActions = own
    }

    /** The phone buzzes when something was chosen or recognized. */
    var vibration by flag("vibration", true)

    // The picture

    var quality by one("quality", Quality.Auto) { it.wire }

    /** On networks that cost by the amount the picture is less sharp, whatever [quality] says. */
    var thrifty by flag("thrifty", false)

    /** The picture fills the phone's screen at the start. Otherwise the whole one can be seen. */
    var fills by flag("fills", false)
    var turning by one("turning", Turning.Phone)

    /** The phone's screen stays on while a PC is shown. */
    var awake by flag("awake", true)

    private val lock = flag("locked", false)

    /** The person opens the lock of the phone before it connects to a PC. */
    var locked by lock

    // Keyboard, sound and microphone

    /** The keyboard opens by itself when the person taps a field for text. */
    var opens by flag("opens", true)

    var keyboard by one("keyboard", KeyboardKind.Phone)

    /** How much the see-through keyboard lets through, and where its letters are. */
    var through by number("through", 0.8f, THROUGH)
    var alphabet by one("alphabet", Alphabet.Qwerty)

    /** What is copied on the phone or on the PC can be pasted on the other one. */
    var clipboard by flag("clipboard", true)

    private var extraKeys by some("extraKeys", FIRST_EXTRAS.toList())
    val extras get() = extraKeys.toSet()
    fun extra(key: Extra, on: Boolean) {
        extraKeys = Extra.entries.filter { if (it == key) on else it in extraKeys }
    }

    private val plays = flag("sound", true)
    var sound by plays

    /** Nobody at the PC hears what it plays while the phone is connected. */
    var silentPc by flag("silentPc", false)

    /** Until the person turns it on again or starts the app again. */
    fun silence() {
        plays.now = false
    }

    init {
        // Once there were only two answers, and this was the other one.
        if (runCatching { saved.getBoolean(ONCE_HELD, false) }.getOrDefault(false) && !saved.contains("hears"))
            saved.edit { putString("hears", Hears.Held.name) }
        if (saved.contains(ONCE_HELD)) saved.edit { remove(ONCE_HELD) }
        // The same here. Who never turned it on gets the new start.
        if (runCatching { saved.getBoolean(ONCE_FITS, false) }.getOrDefault(false) && !saved.contains("suits"))
            saved.edit { putString("suits", Suits.Always.name) }
        if (saved.contains(ONCE_FITS)) saved.edit { remove(ONCE_FITS) }
    }

    /** The screen of a PC gets a size and letters that suit this phone. Every phone is another one, so the others do not hear of it. */
    var suits by one("suits", Suits.Unseen)

    /** When the PC hears this phone. */
    var hears by one("hears", Hears.ByItself)

    private val wants = flag("microphone", true)

    /** What the person wanted last of a microphone that comes on by itself: that it is on, or that it stays off. */
    var microphone by wants

    private val refusal = flag("microphoneRefused", false)

    /** The person said no when Android asked about the microphone. After that only the person begins with it again. */
    var refused by refusal

    private val spoken: Kept<String> = words("tongue", "", { it }, { it })

    /** Which of the phone's languages the person speaks when the phone writes it, such as `en`. Empty: the first one. */
    var tongue by spoken

    /** What turns the speech into text. */
    var writes by one("writes", Writes.Pc)

    // The toolbar

    private var bar by some("tools", FIRST_TOOLS)

    /** What stands in the bar. Without the keyboard it would be of little use. */
    val tools get() = if (Tool.Keyboard in bar) bar else listOf(Tool.Keyboard) + bar
    fun tools(all: List<Tool>) {
        bar = all
    }

    private val beside: Kept<List<String>> = words("shortcuts", FIRST_SHORTCUTS.map { it.saved }, { it.split(',').distinct() }, { it.joinToString(",") })
    private var quick by beside

    /** What stands beside the round button, the nearest first. */
    val shortcuts: List<Knob> get() = quick.mapNotNull { name -> (SHORTCUTS + mine + pcs).find { it.saved == name } }.take(MOST_SHORTCUTS)
    fun shortcuts(all: List<Knob>) {
        quick = all.map { it.saved }
    }

    var buttonSize by one("buttonSize", ButtonSize.Medium)

    /** Where the round button is: on the right side or not, and how far down from 0 to 1. */
    var buttonRight by flag("buttonRight", true)
    var buttonDown by number("buttonDown", 0.82f, 0f..1f)

    var shade by one("shade", Shade.Dark)

    /** The app has the colours of the person's wallpaper. Only Android 12 and newer can do that. */
    var wallpaper by flag("wallpaper", false)

    /** NodeDesk looks by itself whether there is a newer version. */
    var news by flag("news", true)

    private fun mark(name: String): Kept<String?> = Kept(name, null, { it as? String }, { it })
    private val was = mark("news.was")
    private val quiet = mark("news.quiet")

    /** The version that ran here last. */
    var newsWas by was

    /** The version that the person does not want to hear of for a while, and until when. */
    var newsQuiet by quiet

    /**
     * Everything is as it was after the installation. What was explained does not have to be explained again, the
     * shortcuts that the person has made stay in their list, and whoever said no to the microphone is not heard because
     * of this. What is known about versions is no choice. The lock goes only when somebody opens it.
     */
    fun putBack() {
        val these = all - setOf(own, wants, refusal, was, quiet, lock)
        saved.edit { these.forEach { it.back(this) } }
        tell(these.mapNotNull { it.shared }.associateWith { null })
    }

    /** What the others have chosen was taken over at least once. */
    val joined get() = saved.contains(JOINED)

    /**
     * Takes over what the person has chosen on the other phones. `null`: they do not know each other now, for example because
     * nobody is signed in. What the others have not heard of yet goes to [tell].
     */
    fun take(theirs: JSONObject?) {
        if (theirs == null) return saved.edit { remove(JOINED) }
        val first = !joined
        if (first) saved.edit { putBoolean(JOINED, true) }
        // Two phones may both have a first shortcut. The first time none of them gets lost.
        val both = if (first && !theirs.isNull("mine")) together(mineOf(theirs.getString("mine"))) else null
        val news = all.filter { it.shared != null && !theirs.has(it.shared) && it.chosen != null }.associate { it.shared!! to it.chosen }
        saved.edit { for (one in all) if (one.shared != null && theirs.has(one.shared)) one.take(theirs.get(one.shared), this) }
        if (both != null) mine = both
        if (news.isNotEmpty()) tell(news)
    }

    /** [theirs] and after them those of this phone, or `null` if these are among them. What names one of them here still finds it. */
    private fun together(theirs: List<Mine>): List<Mine>? {
        val moved = mutableMapOf<String, String>()
        var next = (theirs + mine).maxOfOrNull { it.id } ?: 0
        val new = mine.mapNotNull { one ->
            val same = theirs.find { it.copy(id = one.id) == one }
            val now = same ?: one.copy(id = ++next)
            moved[one.saved] = now.saved
            now.takeIf { same == null }
        }.take((MOST_MINE - theirs.size).coerceAtLeast(0))
        saved.edit {
            // Only on this phone. If the others have chosen something for the same, that counts.
            for (one in listOf(touching, padding)) if (one.chosen != null) one.now = one.now.mapValues { moved[it.value] ?: it.value }
            if (beside.chosen != null) beside.now = beside.now.map { moved[it] ?: it }
            listOf(touching, padding, beside).filter { it.chosen != null }.forEach { it.save(this) }
        }
        return (theirs + new).takeIf { new.isNotEmpty() }
    }

    private val mode get() = if (touchpad) "touchpad" else "touch"

    /** Nobody has explained yet what the fingers do in the present mode. */
    val newToFingers get() = !knows(mode)

    /** The person has read it. */
    fun knowsFingers() {
        firstTime(mode)
    }

    fun knows(what: String) = saved.getBoolean(KNOWS + what, false)

    /** True only the first time. */
    fun firstTime(what: String): Boolean {
        val first = !knows(what)
        if (first) saved.edit { putBoolean(KNOWS + what, true) }
        return first
    }
}
