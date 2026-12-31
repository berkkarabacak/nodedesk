package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.fail
import org.junit.Test
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.random.Random

// Random hands. Nobody has to think of a gesture before it is tested: whatever fingers do, the rules below count.
// More of them, or others: NODEDESK_ROUNDS=200000 NODEDESK_SEED=7 ./gradlew testDebugUnitTest --rerun

private val SEED = System.getenv("NODEDESK_SEED")?.toInt() ?: 28
private val ROUNDS = System.getenv("NODEDESK_ROUNDS")?.toInt() ?: 5_000

/** Something that happens. Places are in dp on a phone of 1000 by 2000, times in milliseconds. */
private sealed interface HandStep

private data class Down(val finger: Int, val x: Double, val y: Double) : HandStep
private data class Slide(val finger: Int, val x: Double, val y: Double, val time: Int) : HandStep

/** All fingers that are down move in the same way. */
private data class BothMove(val dx: Double, val dy: Double, val time: Int) : HandStep
private data class Up(val finger: Int) : HandStep
private data class Wait(val time: Int) : HandStep

/** Android takes the gesture away. */
private data object Cut : HandStep

/** The phone is turned while fingers are on it. */
private data object Turn : HandStep

/** The keyboard of the phone covers so much, or nothing any more. */
private data class Keyboard(val height: Double) : HandStep

private val OWN = Mine(1, "Notes", setOf(Vk.CTRL, Vk.ALT), 'K'.code)

/** A hand, and how the person wants everything. */
private data class Hand(val touchpad: Boolean, val script: List<HandStep>, val feel: Feel = Feel(), val actions: Map<Gesture, Deed> = FIRST) {
    /** Can be put into a test as it is. */
    override fun toString(): String {
        val (pointer, faster, scroll, reversed, hold, slip) = feel
        val own = actions.filter { (gesture, action) -> FIRST[gesture] != action }.map { (gesture, action) -> "Gesture.$gesture to ${if (action is Mine) "OWN" else "Action.$action"}" }
        return script.joinToString(",\n", "holds(Hand($touchpad, listOf(\n", ",\n") { "    $it" } +
            "), Feel(${pointer}f, $faster, ${scroll}f, $reversed, $hold, ${slip}f), FIRST + mapOf(${own.joinToString()})))"
    }
}

/** A phone of 1000 by 2000 dp whose PC has 2000 by 1000 pixels, so the picture is between 750 and 1250. */
private const val TOP = 750.0
private const val BOTTOM = 1250.0

/** Plays a script on a phone that draws a picture `every` so many milliseconds. The PC answers after `delay`. */
private class Play(hand: Hand, every: Int = 16, private val dp: Float = 1f, private val delay: Int = 40) {
    class Sent(val at: Long, val what: Input)

    val sent = mutableListOf<Sent>()
    val acts = mutableListOf<Deed>()
    val did = mutableListOf<Did>()

    /** What went wrong while it was played. */
    val wrong = mutableListOf<String>()

    private var now = 10_000L
    private val frame = every.toLong()
    private var turned = false
    private val view = Viewport().apply {
        screen(2000, 1000)
        room(phone(), phone())
        picture(2000, 1000)
    }
    private val out = Outbox { sent += Sent(now, it); answer(it) }
    private var changed = false
    private val gestures = Gestures(view, out, dp, {}, { changed = true })
    private val fingers = linkedMapOf<Int, Point>()

    /** As on the phone, [Gestures.tick] is called for every picture only as long as it wants that. */
    private var ticking = false

    // The PC has its own idea of where the pointer is.
    private var pcX = 32768.0
    private var pcY = 32768.0
    private val late = ArrayDeque<Triple<Long, Int, Int>>()

    /** Right and middle clicks since the first finger of this touch, and whether fingers only came and then only went. */
    private var clicks = 0
    private var landed = 0

    /** What fingers did in this touch that is no click, and whether they scrolled. */
    private var deeds = 0
    private var scrolled = false

    /** When something of that happened last, or the third finger or a later one came. */
    private var busyAt = 0L

    /** A finger that comes long after that, or after a cut, begins something new, although others still rest on the phone. */
    private var another = false
    private var clean = true
    private var lifting = false

    /** Nothing may be pressed before another finger comes down. */
    private var cut = false

    init {
        gestures.feel = hand.feel
        gestures.actions = hand.actions
        gestures.touchpad = hand.touchpad
        gestures.act = { acts += it; deeds++; busyAt = now }
        gestures.noticed = { did += it; if (it == Did.Scroll) scrolled = true; if (it != Did.Click) busyAt = now }
        gestures.pointer(pcX.roundToInt(), pcY.roundToInt())
        for (step in hand.script) take(step)
        while (fingers.isNotEmpty()) take(Up(fingers.keys.first()))
        pass(3000)
        if (ticking) wrong += "R2 the phone still draws for it after 3 seconds"
        val before = sent.size
        pass(1000)
        if (sent.size > before) wrong += "R2 something is sent later: ${sent.last().what}"
        look()
    }

    private fun phone() = if (turned) Box(0f, 0f, 2000 * dp, 1000 * dp) else Box(0f, 0f, 1000 * dp, 2000 * dp)
    private fun at(x: Double, y: Double) = Point((x * dp).toFloat(), (y * dp).toFloat())

    private fun take(step: HandStep) {
        when (step) {
            is Down -> if (step.finger !in fingers) {
                if (fingers.isEmpty()) {
                    clicks = 0
                    landed = 0
                    deeds = 0
                    scrolled = false
                    another = false
                    clean = true
                    lifting = false
                    changed = false
                }
                if (lifting) clean = false
                if ((deeds + clicks > 0 || scrolled || landed >= 3) && now - busyAt > 1000) another = true
                landed++
                if (landed >= 3) busyAt = now
                cut = false
                fingers[step.finger] = at(step.x, step.y)
                touch()
            }
            is Slide -> fingers[step.finger]?.let { from -> slide(step.time) { part -> fingers[step.finger] = from + (at(step.x, step.y) - from) * part } }
            is BothMove -> fingers.toMap().let { from ->
                if (from.isNotEmpty()) slide(step.time) { part -> for ((finger, place) in from) fingers[finger] = place + at(step.dx, step.dy) * part }
            }
            is Up -> if (fingers.remove(step.finger) != null) {
                lifting = true
                touch()
                if (fingers.isEmpty()) lifted()
            }
            is Wait -> pass(step.time)
            is Keyboard -> {
                view.room(phone(), phone().run { copy(bottom = bottom - (step.height * dp).toFloat()) })
                changed = false
            }
            Cut -> {
                cancel()
                fingers.clear()
                touch()
            }
            Turn -> {
                turned = !turned
                view.room(phone(), phone())
                changed = false
                cancel()
            }
        }
        if (view.zoom !in 1f..MAX_ZOOM || !view.left.isFinite() || !view.top.isFinite()) wrong += "R3 the picture is at ${view.left} ${view.top}, ${view.zoom} times as large"
    }

    private fun cancel() {
        gestures.cancel()
        if (sent.lastOrNull()?.what != Input.Release) wrong += "R7 the PC keeps something pressed"
        cut = true
        another = true
    }

    /** With an event every 8 milliseconds. */
    private fun slide(time: Int, move: (Float) -> Unit) {
        val steps = (time / 8).coerceAtLeast(1)
        for (n in 1..steps) {
            pass(8)
            move(n.toFloat() / steps)
            touch()
        }
    }

    private fun touch() {
        gestures.touch(now, fingers.toMap())
        ticking = true
    }

    private fun pass(time: Int) {
        val end = now + time
        while (true) {
            val draws = if (ticking) (now / frame + 1) * frame else Long.MAX_VALUE
            val next = minOf(end, draws, late.firstOrNull()?.first ?: Long.MAX_VALUE)
            now = maxOf(now, next)
            while (late.isNotEmpty() && late.first().first <= now) late.removeFirst().let { (_, x, y) -> gestures.pointer(x, y) }
            if (now == draws) ticking = gestures.tick(now)
            if (now >= end) return
        }
    }

    private fun answer(input: Input) {
        if (input is Input.Press && input.down) {
            if (cut) wrong += "R7 something is pressed after the gesture was cut off"
            if (input.button != Button.Left) clicks++
        }
        when (input) {
            is Input.Move -> { pcX = input.x.toDouble(); pcY = input.y.toDouble() }
            is Input.Nudge -> {
                pcX = (pcX + input.dx * EDGE / 2000.0).coerceIn(0.0, EDGE.toDouble())
                pcY = (pcY + input.dy * EDGE / 1000.0).coerceIn(0.0, EDGE.toDouble())
            }
            else -> return
        }
        late += Triple(now + delay, pcX.roundToInt(), pcY.roundToInt())
    }

    /** The last finger is gone. */
    private fun lifted() {
        if (gestures.actions == FIRST) {
            if (clicks > landed) wrong += "R4 $clicks clicks with the right or middle button by $landed fingers"
            if (clean && clicks > 1) wrong += "R4 $clicks clicks with the right or middle button by one touch"
        }
        if (clean && !another && deeds + clicks > 1) wrong += "R11 $deeds actions and $clicks clicks by one touch"
        if (clean && !another && deeds + clicks > 0 && scrolled) wrong += "R11 one touch scrolled and did something else too"
        val pointer = Point(view.xOf(gestures.pointerX), view.yOf(gestures.pointerY))
        // On a slow connection an old place still arrives for a moment.
        if (delay < 100 && changed && gestures.touchpad && view.outside(pointer, 0f).length > dp) wrong += "R10 nobody can see the pointer at $pointer"
    }

    /** What can be said about everything that the PC got. */
    private fun look() {
        val down = mutableSetOf<Button>()
        val times = mutableMapOf<String, Long>()
        for ((n, one) in sent.withIndex()) when (val it = one.what) {
            is Input.Press -> {
                if (it.down && down.isNotEmpty()) wrong += "R1 $it, but $down is still pressed"
                if (if (it.down) !down.add(it.button) else !down.remove(it.button)) wrong += "R1 $it, but it was so already"
                times.clear()
            }
            Input.Release -> down.clear()
            else -> {
                val sane = when (it) {
                    is Input.Move -> it.x in 0..EDGE && it.y in 0..EDGE
                    // No finger gets further than that in 8 milliseconds, and nothing is infinite.
                    is Input.Nudge -> abs(it.dx) < 100_000 && abs(it.dy) < 100_000
                    is Input.Wheel -> abs(it.dx) < 100_000 && abs(it.dy) < 100_000
                    else -> false
                }
                if (!sane) wrong += "R3 $it"
                val kind = it.javaClass.simpleName
                // A button is pressed or let go in the right place, so the last movement before it does not wait.
                val hurries = sent.subList(n + 1, minOf(n + 3, sent.size)).any { next -> next.what is Input.Press }
                if (one.at - (times.put(kind, one.at) ?: 0) < 8 && !hurries) wrong += "R5 two of $kind within 8 milliseconds"
            }
        }
        if (down.isNotEmpty()) wrong += "R1 $down stays pressed"
    }

    /** Buttons in their order, and whether the pointer moved while one was down. */
    val buttons: List<String> get() = buildList {
        var down: Input.Press? = null
        var moved = false
        for (one in sent) when (val it = one.what) {
            is Input.Press, Input.Release -> {
                if (down != null) add("${down.button} ${if (moved) "drags" else "clicks"}")
                down = (it as? Input.Press)?.takeIf { press -> press.down }
                moved = false
            }
            is Input.Move, is Input.Nudge -> moved = true
            else -> {}
        }
    } + acts.map { "$it" }
}

/** Which rule this hand breaks, or `null`. */
private fun broken(hand: Hand): String? {
    val usual = Play(hand)
    usual.wrong.firstOrNull()?.let { return it }
    for (every in listOf(8, 100)) Play(hand, every).run {
        wrong.firstOrNull()?.let { return "$it, with a picture every $every milliseconds" }
        // Whether a finger had rested long enough just before the keyboard came or the gesture was cut off does not matter.
        if (hand.script.any { it is Keyboard }) return@run
        if (buttons != usual.buttons) return "R8 with a picture every $every milliseconds $buttons, usually ${usual.buttons}"
        if (did != usual.did && hand.script.none { it == Cut || it == Turn }) return "R8 with a picture every $every milliseconds $did, usually ${usual.did}"
    }
    Play(hand, delay = 700).run {
        wrong.firstOrNull()?.let { return "$it, on a slow connection" }
        if (buttons != usual.buttons) return "R8 on a slow connection $buttons, usually ${usual.buttons}"
    }
    Play(hand, dp = 3f).run {
        wrong.firstOrNull()?.let { return "$it, on a phone with small pixels" }
        if (buttons != usual.buttons) return "R9 on a phone with small pixels $buttons, usually ${usual.buttons}"
    }
    return null
}

/** Leaves out what is not needed for breaking the same rule. A gesture that has to mean something needs all its steps. */
private fun shortened(hand: Hand, breaks: (Hand) -> String?): Hand {
    val rule = breaks(hand)?.substringBefore(' ')
    if (rule == "M") return hand
    var best = hand
    fun better(script: List<HandStep>) = best.copy(script = script).let { if (breaks(it)?.substringBefore(' ') == rule) { best = it; true } else false }
    var size = best.script.size
    while (size > 0) {
        var from = 0
        while (from < best.script.size) if (!better(best.script.take(from) + best.script.drop(from + size))) from += size
        size /= 2
    }
    return best
}

private fun holds(hand: Hand, name: String = "", breaks: (Hand) -> String? = ::broken) {
    if (breaks(hand) == null) return
    val short = shortened(hand, breaks)
    fail("$name\n${breaks(short)}\n$short")
}

/** Fine enough that hardly any finger stops exactly at a limit, where rounding decides. */
private fun exact(x: Double) = (x * 1000).roundToInt() / 1000.0
private fun Random.within(from: Double, to: Double) = exact(nextDouble(from, to))

/** Somewhere not further than this from the place. */
private fun Random.near(x: Double, y: Double, far: Double): Pair<Double, Double> {
    val (way, angle) = nextDouble(far) to nextDouble(2 * PI)
    return exact(x + way * cos(angle)) to exact(y + way * sin(angle))
}

private fun Random.feel() =
    Feel(nextInt(2, 13) / 4f, nextBoolean(), nextInt(2, 13) / 4f, nextBoolean(), nextInt(5, 21) * 50L, nextInt(4, 25).toFloat())

class GesturesPropertyTest {
    /** Most hands are on the picture. */
    private fun Random.place() = within(20.0, 980.0) to if (nextInt(4) > 0) within(TOP, BOTTOM) else within(20.0, 1980.0)

    private fun Random.finger(): List<HandStep> {
        val (x, y) = place()
        fun near(far: Double, time: Int) = near(x, y, far).let { (x, y) -> Slide(0, x, y, time) }
        return when (nextInt(5)) {
            0 -> listOf(Down(0, x, y), Wait(nextInt(20, 200)), Up(0))
            1 -> listOf(Down(0, x, y), near(6.0, nextInt(8, 100)), Wait(nextInt(1200)), near(20.0, nextInt(8, 100)), Wait(nextInt(200)), Up(0))
            2 -> listOf(Down(0, x, y), near(500.0, nextInt(16, 600)), Wait(nextInt(100)), Up(0))
            3 -> listOf(Down(0, x, y), Wait(nextInt(200, 1100)), near(300.0, nextInt(16, 600)), Up(0))
            else -> listOf(Down(0, x, y), Wait(nextInt(20, 100)), Up(0), Wait(nextInt(30, 300)), Down(0, x, y), near(200.0, nextInt(8, 300)), Up(0))
        }
    }

    private fun Random.fingers(count: Int): List<HandStep> = buildList {
        val (x, y) = place()
        for (finger in 0 until count) {
            add(Down(finger, exact(x + finger * 90), exact(y + within(-40.0, 40.0))))
            if (nextInt(3) > 0) add(Wait(nextInt(60)))
        }
        when (nextInt(4)) {
            0 -> add(Wait(nextInt(700)))
            1 -> add(BothMove(within(-300.0, 300.0), within(-300.0, 300.0), nextInt(16, 500)))
            2 -> place().let { (x, y) -> add(Slide(nextInt(count), x, y, nextInt(16, 500))) }
            else -> {
                add(Slide(0, exact(x - within(0.0, 300.0)), y, nextInt(16, 300)))
                add(Slide(1, exact(x + within(0.0, 300.0)), y, nextInt(16, 300)))
            }
        }
        for (finger in (0 until count).shuffled(this@fingers)) {
            add(Up(finger))
            if (nextBoolean()) add(Wait(nextInt(80)))
        }
    }

    /** Fingers that come, go and move without any sense. */
    private fun Random.nonsense(): List<HandStep> = List(nextInt(1, 12)) {
        val finger = nextInt(4)
        val (x, y) = place()
        when (nextInt(9)) {
            0, 1, 2 -> Down(finger, x, y)
            3 -> Slide(finger, x, y, nextInt(400))
            4 -> BothMove(within(-200.0, 200.0), within(-200.0, 200.0), nextInt(400))
            5, 6 -> Up(finger)
            7 -> Wait(nextInt(1300))
            else -> listOf(Cut, Turn, Keyboard(700.0), Keyboard(0.0)).random(this)
        }
    }

    private fun Random.script(): List<HandStep> = List(nextInt(1, 6)) {
        val hand = when (nextInt(5)) {
            0, 1 -> finger()
            2 -> fingers(2)
            3 -> fingers(3)
            else -> nonsense()
        }
        hand + Wait(if (nextBoolean()) nextInt(400) else nextInt(2500))
    }.flatten()

    /** The same number always makes the same hands. */
    private fun many(salt: Int, rounds: Int, breaks: (Hand) -> String? = ::broken, hand: Random.(Int) -> Hand) =
        repeat(rounds) { round -> holds(Random(SEED * 1_000_003 + salt * 10_000_019 + round).hand(round), "seed $SEED, number $round", breaks) }

    @Test
    fun noButtonStaysDownWhateverTheFingersDo() = many(1, ROUNDS) { round ->
        val feel = if (round % 2 == 0) Feel() else feel()
        val actions = if (round % 4 < 2) FIRST else FIRST.mapValues { (gesture) -> (Action.entries + OWN).filter(gesture::takes).random(this) }
        Hand(nextBoolean(), script(), feel, actions)
    }

    /** However two fingers get there: clearly to the side is one action, and up or down it only scrolls. */
    @Test
    fun twoFingersSwipeOnceOrScrollButNeverBoth() = many(5, ROUNDS / 5, { hand ->
        broken(hand) ?: Play(hand).run {
            val way = hand.script.filterIsInstance<BothMove>().first()
            val means = if (abs(way.dx) < abs(way.dy)) emptyList() else listOf(hand.actions[if (way.dx < 0) Gesture.TwoLeft else Gesture.TwoRight])
            val wheel = sent.map { it.what }.filterIsInstance<Input.Wheel>()
            when {
                acts != means -> "M $acts and not $means"
                means.isNotEmpty() && sent.isNotEmpty() -> "M it did ${sent.map { it.what }} too"
                means.isEmpty() && (wheel.isEmpty() || wheel.any { it.dx != 0 }) -> "M it did not scroll up or down: $wheel"
                else -> null
            }
        }
    }) {
        val (x, y) = within(300.0, 600.0) to within(TOP + 90, BOTTOM - 90)
        val (far, little) = within(60.0, 280.0) * (if (nextBoolean()) 1 else -1) to within(-0.5, 0.5)
        val first = if (nextBoolean()) BothMove(exact(far), exact(far * little), nextInt(40, 400)) else BothMove(exact(far * little), exact(far), nextInt(40, 400))
        Hand(nextBoolean(), buildList {
            add(Down(0, x, y))
            add(Wait(nextInt(60)))
            add(Down(1, exact(x + within(60.0, 100.0)), exact(y + within(-60.0, 60.0))))
            add(first)
            // Whatever they do afterwards, it is the same movement.
            if (nextBoolean()) add(BothMove(within(-200.0, 200.0), within(-200.0, 200.0), nextInt(400)))
            for (finger in listOf(0, 1).shuffled(this@many)) {
                add(Up(finger))
                add(Wait(nextInt(80)))
            }
        }, feel(), FIRST + mapOf(Gesture.TwoLeft to OWN, Gesture.TwoRight to Action.NextDesktop))
    }

    private fun clicks(button: Button) = listOf("$button clicks")

    /** One gesture that means exactly this and nothing else, wherever it is on the picture. */
    private fun exactly(buttons: List<String>) = { hand: Hand ->
        broken(hand) ?: Play(hand).run {
            val place = sent.map { it.what }.filterIsInstance<Input.Move>()
            val (x, y) = hand.script.filterIsInstance<Down>().run { map { it.x }.average() to map { it.y }.average() }
            when {
                this.buttons != buttons -> "M ${this.buttons} and not $buttons"
                sent.any { it.what is Input.Wheel || it.what is Input.Nudge } -> "M ${sent.map { it.what }}"
                hand.touchpad && place.isNotEmpty() -> "M the pointer moved to $place"
                hand.touchpad -> null
                place.size == 1 && abs(place[0].x - x / 1000 * EDGE) < 40 && abs(place[0].y - (y - TOP) / 500 * EDGE) < 40 -> null
                else -> "M it was at $x $y and went to $place"
            }
        }
    }

    /** Nobody can hold a finger still. */
    @Test
    fun aRestingFingerThatTremblesIsAlwaysOneRightClick() = many(2, ROUNDS / 5, exactly(clicks(Button.Right))) {
        val (touchpad, feel) = nextBoolean() to feel()
        val (x, y) = within(30.0, 970.0) to within(TOP + 30, BOTTOM - 30)
        // On the touchpad it is still enough to point with, once it has settled.
        val far = if (touchpad) 0.7 else feel.slip * 0.7
        val end = feel.hold + nextInt(if (touchpad) 800 else 3000)
        val first = near(x, y, if (touchpad) feel.slip * 0.8 else far).let { (x, y) -> Slide(0, x, y, 80) }
        val rests = if (touchpad) first.x to first.y else x to y
        var time = 80
        Hand(touchpad, listOf(Down(0, x, y), first) + buildList {
            while (time < end) {
                val next = nextInt(8, 200)
                add(near(rests.first, rests.second, far).let { (x, y) -> Slide(0, x, y, next) })
                time += next / 8 * 8
            }
        } + Up(0), feel)
    }

    @Test
    fun twoFingersAlwaysTapForOneRightClickAndThreeForAMiddleClick() = many(3, ROUNDS / 5, { hand ->
        exactly(clicks(if (hand.script.any { it is Down && it.finger == 2 }) Button.Middle else Button.Right))(hand)
    }) {
        val count = nextInt(2, 4)
        val (x, y) = within(30.0, 700.0) to within(TOP + 90, BOTTOM - 90)
        val feel = feel()
        val order = (0 until count).toList()
        Hand(nextBoolean(), buildList {
            for (finger in order) {
                if (finger > 0) add(Wait(nextInt(60)))
                add(Down(finger, exact(x + finger * within(60.0, 100.0)), exact(y + within(-60.0, 60.0))))
            }
            // They slip a little, and not all of them leave at once.
            for (finger in order.shuffled(this@many)) if (nextBoolean()) filterIsInstance<Down>()[finger].let { it ->
                add(near(it.x, it.y, 3.0).let { (x, y) -> Slide(finger, x, y, nextInt(8, 60)) })
            }
            add(Wait(nextInt(10, 200)))
            for (finger in order.shuffled(this@many)) {
                add(Up(finger))
                add(Wait(nextInt(80)))
            }
        }, feel)
    }

    /** Beside the picture a finger can scroll, but it hits nothing. */
    @Test
    fun fingersBesideThePictureHitNothing() = many(4, ROUNDS / 5, { hand ->
        broken(hand) ?: Play(hand).run {
            val hit = sent.map { it.what }.filter { it is Input.Press || it is Input.Move }
            if (hit.isEmpty() && acts.isEmpty()) null else "R6 $hit $acts"
        }
    }) {
        Hand(false, List(nextInt(1, 4)) {
            val y = if (nextBoolean()) within(40.0, TOP - 60) else within(BOTTOM + 60, 1960.0)
            val count = nextInt(1, 4)
            List(count) { Down(it, within(20.0, 980.0), y) } + (if (count == 1) Slide(0, within(20.0, 980.0), y, nextInt(500)) else Wait(1)) +
                Wait(nextInt(1200)) + List(count) { Up(it) } + Wait(nextInt(600))
        }.flatten(), feel())
    }

    /** Pictures come rarely when the phone is busy. That must not turn a tap into a drag or swallow it. */
    @Test
    fun aSlowPhoneSendsTheSameClicksAsAFastOne() {
        val (x, y) = 500.0 to 1000.0
        val tap = listOf(Down(0, x, y), Wait(50), Up(0))
        val left = "Left clicks"
        for ((hand, means) in listOf(
            // The button is let go before the second finger comes, so this one may rest for a right click.
            Hand(true, tap + Wait(230) + Down(0, x, y) + Wait(500) + Up(0)) to listOf(left) + clicks(Button.Right),
            Hand(true, tap + Wait(230) + Down(0, x, y) + Slide(0, x + 90, y, 100) + Up(0)) to listOf(left),
            // The finger rested, went a little to the side and stopped there before it was lifted.
            Hand(true, listOf(Down(0, x, y), Wait(500), Slide(0, x + 4, y, 8), Wait(110), Up(0))) to emptyList(),
            // The page has stopped rolling.
            Hand(false, listOf(Down(0, x, y), Slide(0, x, y - 240, 160), Up(0), Wait(1200)) + tap) to listOf(left),
            Hand(false, listOf(Down(0, x, y), Slide(0, x, y - 240, 160), Up(0), Wait(300)) + tap) to emptyList(),
        )) for (every in listOf(8, 16, 100, 400)) assertEquals("$every $hand", means, Play(hand, every).buttons)
        // The page rolls as far as on a fast phone, too.
        val roll = Hand(false, listOf(Down(0, x, y), Slide(0, x, y - 240, 160), Up(0)))
        fun far(every: Int) = Play(roll, every).sent.sumOf { (it.what as? Input.Wheel)?.dy ?: 0 }
        for (every in listOf(8, 100, 400)) assertEquals("$every", far(16).toDouble(), far(every).toDouble(), 40.0)
    }

    /** What the published versions had wrong once: a gesture that only one of the two modes knew. */
    @Test
    fun everyGestureWorksInBothModes() {
        fun hold(time: Int) = listOf(Down(0, 500.0, 1000.0), Wait(time), Up(0))
        fun swipe(x: Double, y: Double) = List(3) { Down(it, 400.0 + it * 90, 1000.0) } + BothMove(x, y, 100) + List(3) { Up(it) }
        fun tap(count: Int) = List(count) { Down(it, 400.0 + it * 90, 1000.0) } + Wait(60) + List(count) { Up(it) }
        val left = "Left clicks"
        for (touchpad in listOf(false, true)) for ((script, means) in listOf(
            tap(1) to listOf(left),
            tap(1) + Wait(100) + tap(1) to listOf(left, left),
            tap(1) + Wait(1000) + tap(1) to listOf(left, left),
            hold(500) to clicks(Button.Right),
            tap(2) to clicks(Button.Right),
            tap(3) to clicks(Button.Middle),
            swipe(-90.0, 5.0) to listOf(Action.NextDesktop),
            swipe(90.0, 5.0) to listOf(Action.PreviousDesktop),
            swipe(5.0, -90.0) to listOf(Action.AllWindows),
            swipe(5.0, 90.0) to emptyList(),
        )) {
            assertEquals("$touchpad $script", means.map { "$it" }, Play(Hand(touchpad, script)).buttons)
            holds(Hand(touchpad, script))
        }
        fun did(touchpad: Boolean, vararg script: HandStep) = Play(Hand(touchpad, script.toList())).run { did.last() to buttons }
        val (one, two) = Down(0, 450.0, 1000.0) to Down(1, 550.0, 1000.0)
        for (touchpad in listOf(false, true)) {
            assertEquals("$touchpad", Did.Scroll to emptyList<Any>(), did(touchpad, one, two, BothMove(0.0, 100.0, 200)))
            assertEquals("$touchpad", Did.Scroll to emptyList<Any>(), did(touchpad, one, two, BothMove(100.0, 0.0, 200)))
            assertEquals("$touchpad", Did.Zoom to emptyList<Any>(), did(touchpad, one, two, Slide(1, 800.0, 1000.0, 200)))
        }
        assertEquals(Did.Drag to listOf("Left drags"), did(false, one, Wait(500), Slide(0, 600.0, 1100.0, 200)))
        assertEquals(Did.Drag to listOf("Left drags"), did(true, one, Up(0), Wait(100), one, Slide(0, 600.0, 1100.0, 200)))
        assertEquals(Did.Scroll to emptyList<Any>(), did(false, one, Slide(0, 450.0, 1100.0, 200)))
        assertEquals(Did.Pointer to emptyList<Any>(), did(true, one, Slide(0, 450.0, 1100.0, 200)))
    }
}
