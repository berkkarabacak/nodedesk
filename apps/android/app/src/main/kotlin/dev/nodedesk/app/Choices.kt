package dev.nodedesk.app

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import kotlin.math.roundToLong
import kotlin.reflect.KProperty

/** Whether the picture turns with the phone. */
enum class Turning { Phone, Upright, Lying }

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

/** The name of a choice that is not saved any more. */
private const val ONCE_HELD = "microphoneHeld"

/**
 * What the person chose and what was explained already. It is the same after a restart: every new value is saved at
 * once. [usualHold] is how long a finger rests everywhere else on this phone, in seconds.
 */
class Choices(private val saved: SharedPreferences, usualHold: Float = 0.4f) {
    private val all = mutableListOf<Kept<*>>()

    /** One choice. What is saved but makes no sense counts as not chosen. */
    private inner class Kept<T>(
        private val name: String, private val start: T,
        private val read: SharedPreferences.(String) -> T?, private val write: SharedPreferences.Editor.(String, T) -> Unit,
    ) {
        var now by mutableStateOf(if (saved.contains(name)) runCatching { saved.read(name) }.getOrNull() ?: start else start)

        init {
            all += this
        }

        operator fun getValue(owner: Any?, property: KProperty<*>) = now
        operator fun setValue(owner: Any?, property: KProperty<*>, value: T) {
            now = value
            saved.edit { write(name, value) }
        }

        fun back(editor: SharedPreferences.Editor) {
            now = start
            editor.remove(name)
        }
    }

    private fun flag(name: String, start: Boolean) = Kept(name, start, { getBoolean(it, start) }, { key, on -> putBoolean(key, on) })

    private fun number(name: String, start: Float, range: ClosedFloatingPointRange<Float>) =
        Kept(name, start, { getFloat(it, start).takeIf { value -> value in range } }, { key, value -> putFloat(key, value) })

    private inline fun <reified T : Enum<T>> one(name: String, start: T, crossinline called: (T) -> String = { it.name }) =
        Kept(name, start, { enumValues<T>().find { one -> called(one) == getString(it, null) } }, { key, value -> putString(key, called(value)) })

    /** Names that this version does not know are skipped. */
    private inline fun <reified T : Enum<T>> some(name: String, start: List<T>) = Kept(
        name, start, { key -> getString(key, null)?.split(',')?.mapNotNull { word -> enumValues<T>().find { it.name == word } }?.distinct() },
        { key, value -> putString(key, value.joinToString(",") { it.name }) },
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

    private val own: Kept<List<Mine>> = Kept("mine", emptyList(), { getString(it, null)?.let(::mineOf) }, { key, all -> putString(key, json(all)) })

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

    /** Whether a gesture or a button is there for it. */
    fun uses(one: Mine) = one in shortcuts || listOf(true, false).any { one in actions(it).values }

    /** A gesture that used it does again what it did at first, and beside the round button its place is gone. */
    fun drop(one: Mine) {
        mine = mine.filter { it.id != one.id }
    }

    /** What gestures do that the person has changed, such as `Hold=Keyboard`. What this version does not know counts as not changed. */
    private var touchActions by changes("touchActions")
    private var padActions by changes("padActions")

    private fun changes(name: String): Kept<Map<Gesture, String>> = Kept(name, emptyMap(), { getString(it, null)?.let(::read) }, { key, map ->
        putString(key, map.entries.joinToString(",") { (gesture, deed) -> "${gesture.name}=$deed" })
    })

    private fun read(text: String): Map<Gesture, String> = text.split(',').mapNotNull { pair ->
        Gesture.entries.find { it.name == pair.substringBefore('=') }?.to(pair.substringAfter('=', ""))
    }.toMap()

    fun actions(touchpad: Boolean): Map<Gesture, Deed> = FIRST + (if (touchpad) padActions else touchActions).mapNotNull { (gesture, name) ->
        (Action.entries + mine).find { it.saved == name && gesture.takes(it) }?.let { gesture to it }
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
    }

    /** When the PC hears this phone. */
    var hears by one("hears", Hears.ByItself)

    private val wants = flag("microphone", true)

    /** What the person wanted last of a microphone that comes on by itself: that it is on, or that it stays off. */
    var microphone by wants

    private val refusal = flag("microphoneRefused", false)

    /** The person said no when Android asked about the microphone. After that only the person begins with it again. */
    var refused by refusal

    private val spoken: Kept<String> = Kept("tongue", "", { getString(it, null) }, { key, value -> putString(key, value) })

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

    private var quick by Kept(
        "shortcuts", FIRST_SHORTCUTS.map { it.saved }, { getString(it, null)?.split(',')?.distinct() }, { key, all -> putString(key, all.joinToString(",")) },
    )

    /** What stands beside the round button, the nearest first. */
    val shortcuts: List<Knob> get() = quick.mapNotNull { name -> (SHORTCUTS + mine).find { it.saved == name } }.take(MOST_SHORTCUTS)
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

    private fun mark(name: String): Kept<String?> = Kept(name, null, { getString(it, null) }, { key, value -> putString(key, value) })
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
    fun putBack() = saved.edit { (all - setOf(own, wants, refusal, was, quiet, lock)).forEach { it.back(this) } }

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
