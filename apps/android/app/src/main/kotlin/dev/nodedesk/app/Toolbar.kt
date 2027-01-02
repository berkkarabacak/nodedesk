package dev.nodedesk.app

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateIntOffsetAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.BoxWithConstraintsScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.changedToDownIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.coerceAtMost
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlin.math.ceil
import kotlin.math.roundToInt

// The bar stands below the picture if there is room, otherwise there is the round button with its shortcuts. Both open the
// menu, and what is a shortcut is in the bar too.

/** The bar appears when so much is free below the picture, and goes when less than the other one is left. In dp. */
private const val ENOUGH = 120f
private const val TOO_LITTLE = 88f

/** Whether the bar stands there. Two limits, because one would make it come and go with every small movement. */
fun standing(stands: Boolean, free: Float) = free >= if (stands) TOO_LITTLE else ENOUGH

/** The same for the button with the name of the PC above the bar. */
private const val ENOUGH_FOR_BOTH = 176f
private const val TOO_LITTLE_FOR_BOTH = 140f

fun both(stand: Boolean, free: Float) = free >= if (stand) TOO_LITTLE_FOR_BOTH else ENOUGH_FOR_BOTH

/** A button of the bar or beside the round one, the gap between two in the bar, and what is around all of them there. In dp. */
const val BUTTON = 48
private const val SPACE = 4
private const val EDGES = 16

/** A finger rests so many milliseconds on the microphone's shortcut before the PC hears it. Until then it may want to move the buttons. */
private const val RESTS = 150L

/**
 * Which buttons the bar has in this [width] in dp. The one for the menu always fits, and so does the first one. Every
 * one of the [shortcuts] is there too, but only once. If there is little room, the last ones of the others are left out.
 */
fun fitting(tools: List<Knob>, shortcuts: List<Knob>, width: Float): List<Knob> {
    val most = (((width - EDGES + SPACE) / (BUTTON + SPACE)).toInt() - 1).coerceAtLeast(1)
    val all = (tools + shortcuts).distinct()
    val out = all.filter { it != Tool.Keyboard && it !in shortcuts }.takeLast((all.size - most).coerceAtLeast(0))
    return (all - out.toSet()).take(most)
}

/** What the present PC can do. Without its AI helper there is the button for pasting in that place. */
fun usable(tools: List<Knob>, helper: Boolean, files: Boolean, microphone: Boolean): List<Knob> = tools.mapNotNull {
    when (it) {
        Tool.Helper -> if (helper) it else Tool.Paste
        Tool.Files -> it.takeIf { files }
        Tool.Microphone -> if (microphone) it else Tool.Talk
        else -> it
    }
}.distinct()

private enum class Part { Main, Quality, Fit, Screens }

/** What the buttons do, wherever they are. */
class Hands(
    val model: Model, val remote: Remote, val view: RemoteView,
    val menu: (Boolean) -> Unit, val choose: () -> Unit, val speak: () -> Unit, val help: () -> Unit, val settings: () -> Unit, val cards: () -> Unit,
) {
    /** The keyboard makes room for a card. Below the fold it is in nobody's way. */
    private fun aside() {
        if (view.lap == 0) view.type(false)
    }

    /** The cards of the open PCs. */
    fun pcs() {
        menu(false)
        aside()
        view.keep { if (model.remote === remote) cards() }
    }

    /** To the PC that comes so many places after this one, at once. */
    fun next(by: Int) {
        menu(false)
        if (model.beside(by) == null) model.notice = R.string.notice_only
        // The person may be quicker than the small picture.
        else view.keep { if (model.remote === remote) model.beside(by)?.let { model.choose(it.id) } }
    }

    /** To a certain PC. If it is not open, this connects to it. */
    fun to(id: String) {
        menu(false)
        if (remote.id != id) view.keep { if (model.remote === remote) model.choose(id) }
    }

    fun keyboard() {
        menu(false)
        view.turnKeyboard()
    }

    fun rightClick(on: Boolean) {
        menu(false)
        view.rightNext(on)
        model.notice = R.string.notice_right_click.takeIf { on }
    }

    fun touchpad(on: Boolean) {
        menu(false)
        model.choices.touchpad = on
        if (model.choices.newToFingers) help() else model.notice = if (on) R.string.notice_touchpad else R.string.notice_touch
    }

    fun helper() {
        menu(false)
        view.type(false)
        remote.helperOpen = true
    }

    fun files() {
        menu(false)
        choose()
    }

    fun fill() {
        menu(false)
        view.fill(!view.enlarged)
    }

    /** A PC that cannot hear the phone can still get what the person says as text. */
    fun microphone() {
        if (!remote.microphone && model.talk.there) talk() else if (model.switchMicrophone()) speak()
    }

    fun talk() {
        menu(false)
        val all = view.resources.configuration.locales
        if (model.switchTalk(chosen(tongues(List(all.size()) { all[it] }), model.choices.tongue)?.toLanguageTag())) speak()
    }

    /** The PC gets what it needs to hear this phone. */
    fun hear() {
        menu(false)
        aside()
        model.letHear()
    }

    /** The bars for both directions of the sound. */
    fun check() {
        menu(false)
        aside()
        model.check(true)
    }
}

/** 8 dp away from every edge, but above and below only if a button still fits then: a phone that lies with its keyboard open is low. */
private val ROOM = Modifier.layout { room, all ->
    val side = 8.dp.roundToPx()
    val end = ((all.maxHeight - ceil(BUTTON.dp.toPx()).toInt()) / 2).coerceIn(0, side)
    val inner = room.measure(Constraints.fixed((all.maxWidth - 2 * side).coerceAtLeast(0), all.maxHeight - 2 * end))
    layout(all.maxWidth, all.maxHeight) { inner.place(side, end) }
}

/** The round button or the bar, and the menu that both of them open. [sign]: the place of the microphone's sign, if it can have one. */
@Composable
fun Toolbar(hands: Hands, open: Boolean, sign: Box?, modifier: Modifier) {
    // Where the room for the buttons begins on the page.
    var corner by remember { mutableStateOf(Offset.Zero) }
    BoxWithConstraints(modifier.fillMaxSize().then(ROOM).onGloballyPositioned { corner = it.positionInRoot() }) { Everything(hands, open, sign, corner) }
}

@Composable
private fun BoxWithConstraintsScope.Everything(hands: Hands, open: Boolean, sign: Box?, corner: Offset) {
    val (model, remote, view) = Triple(hands.model, hands.remote, hands.view)
    // The name above the bar does the same.
    val others = if (model.pcs.size > 1 && !view.named) listOf(Others) else emptyList()
    val shortcuts = others + usable(model.choices.shortcuts, remote.helper != null, remote.files, remote.microphone)
    val lying = maxWidth > maxHeight
    // Larger letters need more room.
    val letters = LocalDensity.current.fontScale.coerceAtLeast(1f)
    // A phone that lies has little height. An unfolded one or a tablet has room for words on one line.
    val width = if (lying) ((if (maxHeight < 480.dp) 336.dp else 400.dp) * letters).coerceAtMost(maxWidth * 0.45f) else 560.dp
    val touched = Modifier.pointerInput(view) {
        awaitPointerEventScope {
            while (true) if (awaitPointerEvent(PointerEventPass.Initial).changes.any { it.changedToDownIgnoreConsumed() }) view.touched()
        }
    }
    if (open) {
        // A touch beside the menu closes it and does not reach the PC.
        Box(Modifier.fillMaxSize().then(touched).pointerInput(Unit) { detectTapGestures(onPress = { hands.menu(false) }) })
    } else if (!view.bar) RoundButton(hands, shortcuts, touched, constraints.maxWidth, constraints.maxHeight, sign, corner)
    val bar = view.bar && !open
    AnimatedVisibility(bar, Modifier.align(Alignment.BottomCenter), enter = fadeIn(Motion.fade()), exit = fadeOut(Motion.fade())) {
        val tools = usable(model.choices.tools, remote.helper != null, remote.files, remote.microphone)
        Column(touched.padding(bottom = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
            if (view.named) Box {
                NameButton(hands)
                Fading(!bar)
            }
            Bar(hands, fitting(others + tools, shortcuts, this@Everything.maxWidth.value), bar, Modifier)
        }
    }
    val side = if (!lying) Alignment.BottomCenter else if (model.choices.buttonRight) Alignment.CenterEnd else Alignment.CenterStart
    AnimatedVisibility(
        open, Modifier.align(side), enter = fadeIn(Motion.fade()) + scaleIn(Motion.move(), 0.95f), exit = fadeOut(Motion.fade()) + scaleOut(Motion.move(), 0.95f),
    ) {
        Box {
            Menu(hands, width, (this@Everything.maxHeight * if (lying) 1f else 0.8f), touched)
            Fading(!open)
        }
    }
}

/** What fades away takes no more taps, and lets none through to the PC. */
@Composable
private fun BoxScope.Fading(on: Boolean) {
    if (on) Box(Modifier.matchParentSize().pointerInput(Unit) { detectTapGestures {} })
}

/** Always there, below the picture. It never moves the picture, and a tap beside it is for the PC. */
@Composable
private fun Bar(hands: Hands, tools: List<Knob>, there: Boolean, modifier: Modifier) = Box(modifier) {
    Row(
        Modifier.background(roles.surfaceContainerHigh, CircleShape).pointerInput(Unit) { detectTapGestures {} }.padding((EDGES / 2).dp),
        Arrangement.spacedBy(SPACE.dp),
    ) {
        val face: Face = { label, on, touch -> ButtonFace(label, on, Color.Transparent, Modifier, touch) }
        for (tool in tools) key(tool) { ToolButton(hands, tool, face) }
        Press(face, R.drawable.ic_menu, R.string.toolbar_open) { hands.menu(true) }
    }
    Fading(!there)
}

/** What stands on a button: a symbol, with a [count] on its corner, or [letters] on a shortcut that the person has made. The [name] is read out. */
private class Label(val name: Words, @param:DrawableRes val symbol: Int, val letters: String? = null, val count: Int = 0)

/** Draws a button: what stands on it, whether it is on, and what notices the finger. */
private typealias Face = @Composable (Label, Boolean, Modifier) -> Unit

/** What the button does and how it shows its state. [rests]: the finger has to rest on it so long before it is heard. */
@Composable
private fun ToolButton(hands: Hands, tool: Knob, face: Face, rests: Long = 0) {
    val (model, remote, view) = Triple(hands.model, hands.remote, hands.view)
    if (tool is Mine) return Press(face, Label(tool.called, 0, letters(tool.name))) { view.act(tool) }
    if (tool is ToPc) return Press(face, Label(tool.called, 0, letters(tool.name))) { hands.to(tool.id) }
    if (tool == Others) {
        val count = model.pcs.size
        return Press(face, Label(Words(R.string.open_pcs_count, remote.name, "$count"), R.drawable.ic_pc, count = count)) { hands.pcs() }
    }
    when (tool as Tool) {
        Tool.Keyboard -> Press(face, if (view.typing) R.drawable.ic_hide_keyboard else tool.symbol, tool.title, view.typing) { hands.keyboard() }
        Tool.RightClick -> Press(face, tool.symbol, tool.title, view.rightNext) { hands.rightClick(!view.rightNext) }
        Tool.Mode -> {
            val pad = model.choices.touchpad
            Press(
                face, if (pad) R.drawable.ic_touchpad else R.drawable.ic_touch, tool.title,
                state = stringResource(if (pad) R.string.touchpad else R.string.touch),
            ) { hands.touchpad(!pad) }
        }
        Tool.Helper -> Press(face, tool.symbol, R.string.helper) { hands.helper() }
        Tool.Paste -> {
            val context = LocalContext.current
            Press(face, tool.symbol, tool.title) { paste(context, model, view) }
        }
        Tool.Files -> Press(face, tool.symbol, tool.title) { hands.files() }
        Tool.Fill -> Press(
            face, if (view.enlarged) R.drawable.ic_whole else tool.symbol, if (view.enlarged) R.string.whole else R.string.fill,
        ) { hands.fill() }
        Tool.Sound -> {
            val on = model.choices.sound
            Press(face, if (on) R.drawable.ic_sound_on else R.drawable.ic_sound_off, tool.title, on) { model.sound(!on) }
        }
        Tool.Microphone -> {
            val on = remote.mic != Mic.Off
            if (model.choices.hears == Hears.Held) Held(hands, rests) { now, press -> face(Label(tool.called, tool.symbol), now, press) }
            else Press(face, if (on) R.drawable.ic_speak else R.drawable.ic_speak_off, tool.title, on) { hands.microphone() }
        }
        Tool.Talk -> Press(face, if (model.talk.on) R.drawable.ic_stop else tool.symbol, tool.title, model.talk.on) { hands.talk() }
        Tool.Settings -> Press(face, tool.symbol, tool.title) { hands.settings() }
    }
}

/** [on]: `null` for a button that only does something. */
@Composable
private fun Press(face: Face, @DrawableRes symbol: Int, @StringRes name: Int, on: Boolean? = null, state: String? = null, click: () -> Unit) =
    Press(face, Label(Words(name), symbol), on, state, click)

@Composable
private fun Press(face: Face, label: Label, on: Boolean? = null, state: String? = null, click: () -> Unit) {
    val feel = rememberBuzz()
    val press = {
        feel(Buzz.Tap)
        click()
    }
    val touch = if (on == null) Modifier.clickable(role = Role.Button, onClick = press) else Modifier.toggleable(on, role = Role.Switch) { press() }
    face(label, on == true, if (state == null) touch else touch.semantics { stateDescription = state })
}

/** Round, and with corners while it is on. It stands on [back]. [touch] notices the finger. */
@Composable
private fun ButtonFace(label: Label, on: Boolean, back: Color, modifier: Modifier, touch: Modifier) {
    val name = label.name.text()
    val color by animateColorAsState(if (on) roles.primary else back, Motion.fade(), label = "button")
    val shape = if (on) MaterialTheme.shapes.medium else CircleShape
    val edge = if (back == Color.Transparent) Modifier else Modifier.border(1.dp, roles.onSurfaceVariant.copy(alpha = 0.6f), shape)
    Box(modifier.size(BUTTON.dp).clip(shape).background(color).then(edge).then(touch).semantics { contentDescription = name }, Alignment.Center) {
        val ink = if (on) roles.onPrimary else roles.onSurface
        if (label.count > 0) Count(label.count, Modifier.align(Alignment.TopEnd).padding(top = 5.dp, end = 5.dp))
        if (label.letters == null) Symbol(label.symbol, ink) else Letters(label.letters, ink, Modifier.padding(horizontal = 5.dp))
    }
}

/** They take the place of a symbol, so they are as large as they fit and do not grow with the other letters of the phone. */
@Composable
fun Letters(letters: String, ink: Color, modifier: Modifier = Modifier, largest: Dp = 17.dp) = with(LocalDensity.current) {
    Text(
        letters, modifier.clearAndSetSemantics {}, ink, TextAutoSize.StepBased(7.dp.toSp(), largest.toSp(), 0.5.dp.toSp()),
        textAlign = TextAlign.Center, maxLines = 1, softWrap = false, style = MaterialTheme.typography.labelLarge.copy(lineHeight = TextUnit.Unspecified, letterSpacing = 0.sp),
    )
}

/**
 * The PC hears the phone only while the finger stays on it. [face] gets whether it does, and what notices the finger.
 * [rests]: a finger that moves before so many milliseconds are over wants something else.
 */
@Composable
private fun Held(hands: Hands, rests: Long = 0, face: @Composable (Boolean, Modifier) -> Unit) {
    val feel = rememberBuzz()
    val speak by rememberUpdatedState(hands.speak)
    val on = hands.remote.mic != Mic.Off
    val state = stringResource(if (on) R.string.on else R.string.off_short)
    val hold = stringResource(R.string.microphone_hold)
    // It may disappear below the finger, and then nobody would notice that it is lifted.
    DisposableEffect(Unit) { onDispose { hands.model.hold(false) } }
    val press = Modifier.pointerInput(rests) {
        awaitEachGesture {
            awaitFirstDown().consume()
            if (rests > 0) {
                var moved = false
                val lifted = withTimeoutOrNull(rests) { waitForUpOrCancellation().also { moved = it == null } }
                // A short tap says how it is meant.
                if (lifted != null) hands.microphone()
                if (lifted != null || moved) return@awaitEachGesture
            }
            hands.model.hold(true)
            feel(Buzz.Hold)
            speak()
            // Now it speaks, wherever it goes, and moves nothing any more.
            do {
                val event = awaitPointerEvent()
                event.changes.forEach { it.consume() }
            } while (event.changes.any { it.pressed })
            hands.model.hold(false)
        }
    }.semantics {
        role = Role.Button
        stateDescription = state
        onClick(hold) { hands.microphone(); true }
    }
    face(on, press)
}

/**
 * The round button and its shortcuts. Any of them can be dragged, and then all move together and nothing is pressed.
 * They stick to the nearest side and fade when they are not used. They fade even more while the pointer moves below them,
 * so that the person sees where it is. If no shortcut shows that the next tap is a right-click, the round button does.
 * Holding it opens and closes the keyboard.
 */
@Composable
private fun RoundButton(
    hands: Hands, tools: List<Knob>, modifier: Modifier, width: Int, height: Int, sign: Box?, corner: Offset,
) {
    val (model, remote, view) = Triple(hands.model, hands.remote, hands.view)
    val choices = model.choices
    val dp = LocalDensity.current.density
    val round = choices.buttonSize.dp * dp
    val feel = rememberBuzz()
    /** The middle of the round button while a finger moves it, and how all of them stood before that. */
    var held by remember { mutableStateOf<Offset?>(null) }
    var lifted by remember { mutableStateOf<Cluster?>(null) }
    var used by remember { mutableIntStateOf(0) }
    var faded by remember { mutableStateOf(false) }
    LaunchedEffect(used) {
        faded = false
        delay(2_500)
        faded = true
    }
    fun wanted(right: Boolean, down: Float) = Wanted(width.toFloat(), height.toFloat(), round, dp, tools.size, right, down)
    fun here(box: Box) = box.moved(-corner.x, -corner.y)
    val dragged = held
    // A finger may take the group everywhere, and it stays as it is meanwhile. When the finger is lifted, it makes room for
    // what has to stay free.
    val group = if (dragged != null) lifted?.taken(dragged.x, dragged.y, width.toFloat(), height.toFloat()) ?: return
    else cluster(wanted(choices.buttonRight, choices.buttonDown), sign?.let(::here), view.typed.map(::here)) ?: return
    val hull = group.hull.moved(corner.x, corner.y)
    SideEffect { view.button = hull }
    DisposableEffect(Unit) { onDispose { view.button = Box(0f, 0f, 0f, 0f) } }
    val place by animateIntOffsetAsState(group.round.corner(), if (dragged == null) Motion.move() else snap(), label = "place")
    val speaks = choices.hears == Hears.Held && remote.mic != Mic.Off
    val alpha by animateFloatAsState(
        if (dragged != null || speaks) 1f else if (view.hidden) 0.15f else if (faded && !view.rightNext) 0.45f else 1f, label = "alpha",
    )
    val now by rememberUpdatedState(group)
    val room by rememberUpdatedState(width to height)
    val drag = Modifier.systemGestureExclusion().pointerInput(Unit) { // A drag of a button must not be the system's gesture for going back.
        awaitPointerEventScope {
            while (true) if (awaitPointerEvent(PointerEventPass.Initial).changes.any { it.changedToDownIgnoreConsumed() }) used++
        }
    }.pointerInput(Unit) {
        detectDragGestures(
            {
                lifted = now
                held = now.round.run { Offset((left + right) / 2, (top + bottom) / 2) }
            },
            {
                held?.let {
                    choices.buttonRight = it.x > room.first / 2
                    choices.buttonDown = part(it.y, now.round.width, room.second)
                }
                held = null
                used++
            },
            { held = null },
        ) { _, way ->
            held = held?.let { Offset((it.x + way.x).coerceIn(0f, room.first.toFloat()), (it.y + way.y).coerceIn(0f, room.second.toFloat())) }
        }
    }
    group.shortcuts.zip(tools).forEach { (box, tool) ->
        key(tool) {
            val beside by animateIntOffsetAsState(box.corner() - group.round.corner(), Motion.move(), label = "shortcut")
            val goal by rememberUpdatedState(box.corner())
            // It may disappear below the finger that drags it.
            DisposableEffect(Unit) { onDispose { held = null } }
            ToolButton(hands, tool, { label, on, touch ->
                ButtonFace(label, on, roles.surfaceContainerHigh, Modifier.offset { place + beside }.then(modifier).alpha(alpha), drag.onceStill { place + beside == goal }.then(touch))
            }, RESTS)
        }
    }
    val hold = stringResource(if (view.typing) R.string.keyboard_hide else R.string.keyboard)
    Box(
        Modifier.offset { place }.size((group.round.width / dp).dp).then(modifier).alpha(alpha).clip(CircleShape).background(roles.surfaceContainerHigh)
            .border(1.dp, roles.onSurfaceVariant.copy(alpha = 0.6f), CircleShape).then(drag).onceStill { place == now.round.corner() }
            .combinedClickable(
                role = Role.Button, hapticFeedbackEnabled = false, onLongClickLabel = hold,
                onLongClick = {
                    feel(Buzz.Hold)
                    hands.keyboard()
                },
            ) { hands.menu(true) },
        Alignment.Center,
    ) {
        val (symbol, color) = if (view.rightNext && Tool.RightClick !in tools.take(group.shortcuts.size)) R.drawable.ic_right_click to roles.primary else R.drawable.ic_menu to roles.onSurface
        Symbol(symbol, color, label = stringResource(R.string.toolbar_open))
    }
}

/** While buttons slide to another place, the finger is meant for what was there a moment ago. It can still drag them. */
private fun Modifier.onceStill(still: () -> Boolean) = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { if (it.changedToDown() && !still()) it.consume() }
    }
}

/** How far down the middle of the round button is, from 0 to 1. */
private fun part(middle: Float, round: Float, height: Int) = if (height > round) ((middle - round / 2) / (height - round)).coerceIn(0f, 1f) else 0f

private fun Box.corner() = IntOffset(left.roundToInt(), top.roundToInt())

/** Everything that can be done with the connection. */
@Composable
private fun Menu(hands: Hands, width: Dp, height: Dp, modifier: Modifier) {
    val (model, remote, view) = Triple(hands.model, hands.remote, hands.view)
    var part by remember { mutableStateOf(Part.Main) }
    val patience = LocalAccessibilityManager.current?.calculateRecommendedTimeoutMillis(10_000, containsControls = true) ?: 10_000
    var touched by remember { mutableStateOf(false) }
    // It closes when nobody has touched it for a while. Who tries sizes looks at each of them first.
    LaunchedEffect(part, touched) {
        if (touched || part == Part.Fit) return@LaunchedEffect
        delay(patience)
        hands.menu(false)
    }
    val fingers = Modifier.pointerInput(Unit) {
        awaitPointerEventScope {
            while (true) touched = awaitPointerEvent(PointerEventPass.Initial).changes.any { it.pressed }
        }
    }
    Surface(
        modifier.widthIn(max = width).fillMaxWidth().heightIn(max = height).then(fingers).pointerInput(Unit) { detectTapGestures {} },
        MaterialTheme.shapes.extraLarge, roles.surfaceContainer,
    ) {
        // The way out is always in sight, unless it would take the room of everything else.
        val stays = part == Part.Main && height >= 320.dp * LocalDensity.current.fontScale.coerceAtLeast(1f)
        val leave = @Composable {
            Line(R.drawable.ic_leave, R.string.leave, Modifier.fillMaxWidth(), roles.errorContainer, roles.onErrorContainer, hands.model::leave)
        }
        val scroll = rememberScrollState()
        Column(Modifier.padding(12.dp)) {
            Column(Modifier.weight(1f, false).fadeBelow(scroll, roles.surfaceContainer).verticalScroll(scroll)) {
                when (part) {
                    Part.Main -> Main(hands) { part = it }
                    Part.Quality -> {
                        Head(R.string.quality) { part = Part.Main }
                        for (level in Quality.entries) Option(stringResource(level.title), stringResource(level.about), model.quality == level) {
                            model.quality(level)
                            hands.menu(false)
                        }
                    }
                    Part.Fit -> {
                        Head(R.string.fit) { part = Part.Main }
                        val on = remote.fit != Fitting.Off
                        Option(stringResource(R.string.on), stringResource(R.string.fit_text), on) { if (!on) model.suits(Suits.Always) }
                        Option(stringResource(R.string.off_short), stringResource(R.string.fit_off_text), !on) { if (on) model.suits(Suits.Never) }
                        remote.fitted?.takeIf { on }?.let { now ->
                            Several(R.string.fit_size, now.sizes, remote.size?.let { now.size }, { stringResource(R.string.screen_size, "${it.width}", "${it.height}") }) { model.size(it) }
                            Several(R.string.fit_scale, now.scales, remote.scale?.let { now.scale }, { stringResource(R.string.percent, "$it") }) { model.scale(it) }
                        }
                    }
                    Part.Screens -> {
                        Head(R.string.screens) { part = Part.Main }
                        for (display in remote.displays) {
                            val size = stringResource(R.string.screen_size, "${display.width}", "${display.height}")
                            Option(display.name, size, display.id == remote.display) {
                                model.show(display)
                                view.writer.forget()
                                hands.menu(false)
                            }
                        }
                    }
                }
                if (part == Part.Main && !stays) {
                    Spacer(Modifier.size(8.dp))
                    leave()
                }
            }
            if (stays) {
                Spacer(Modifier.size(8.dp))
                leave()
            }
        }
    }
}

val Quality.title @StringRes get() = when (this) {
    Quality.Auto -> R.string.quality_auto
    Quality.Saver -> R.string.quality_saver
    Quality.Sharp -> R.string.quality_sharp
}

val Quality.about @StringRes get() = when (this) {
    Quality.Auto -> R.string.quality_auto_text
    Quality.Saver -> R.string.quality_saver_text
    Quality.Sharp -> R.string.quality_sharp_text
}

@Composable
private fun Main(hands: Hands, turn: (Part) -> Unit) {
    val context = LocalContext.current
    val (model, remote, view) = Triple(hands.model, hands.remote, hands.view)
    val choices = model.choices
    Row(Modifier.fillMaxWidth().selectableGroup(), Arrangement.spacedBy(GAP)) {
        for (touchpad in listOf(true, false)) {
            val on = choices.touchpad == touchpad
            val color = if (on) roles.onPrimary else roles.onSurface
            val (outer, inner) = 24.dp to 6.dp
            val shape = if (touchpad) RoundedCornerShape(outer, inner, inner, outer) else RoundedCornerShape(inner, outer, outer, inner)
            Row(
                Modifier.weight(1f).heightIn(min = 56.dp).clip(shape).background(if (on) roles.primary else roles.surfaceContainerHighest)
                    .selectable(on, role = Role.RadioButton) { hands.touchpad(touchpad) }.padding(8.dp),
                Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
            ) {
                Symbol(if (touchpad) R.drawable.ic_touchpad else R.drawable.ic_touch, color, 20.dp)
                Text(stringResource(if (touchpad) R.string.touchpad else R.string.touch), color = color, style = MaterialTheme.typography.labelLarge)
            }
        }
    }
    Spacer(Modifier.size(8.dp))
    val state = @Composable { on: Boolean -> stringResource(if (on) R.string.on else R.string.off_short) }
    Cells(buildList {
        add { Cell(R.drawable.ic_keyboard, R.string.keyboard, it, view.typing, state(view.typing)) { hands.keyboard() } }
        add { Cell(if (model.talk.on) R.drawable.ic_stop else R.drawable.ic_talk, R.string.talk, it, model.talk.on, state(model.talk.on)) { hands.talk() } }
        add { Cell(R.drawable.ic_right_click, R.string.right_click, it, view.rightNext, stringResource(R.string.right_click_next)) { hands.rightClick(!view.rightNext) } }
        add {
            val on = choices.sound
            Cell(if (on) R.drawable.ic_sound_on else R.drawable.ic_sound_off, R.string.sound, it, on, state(on)) { model.sound(!on) }
        }
        if (remote.microphone) add { place ->
            val on = remote.mic != Mic.Off
            if (choices.hears == Hears.Held) Held(hands) { now, press ->
                CellFace(R.drawable.ic_speak, stringResource(R.string.microphone), place, now, stringResource(R.string.microphone_hold), press)
            } else Cell(if (on) R.drawable.ic_speak else R.drawable.ic_speak_off, R.string.microphone, place, on, state(on)) {
                hands.menu(false)
                hands.microphone()
            }
        }
        // Whoever looks for the microphone finds it here also before the PC has one.
        else if (remote.cable) add { Cell(R.drawable.ic_speak_off, R.string.microphone, it, null, stringResource(R.string.hear_set_up)) { hands.check() } }
        if (remote.dims) add {
            val on = remote.dark != Dark.Off
            Cell(R.drawable.ic_dark, R.string.dark, it, on, state(on)) { model.dark(!on) }
        }
        if (remote.fits) add {
            val on = remote.fit != Fitting.Off
            Cell(R.drawable.ic_fit, R.string.fit, it, null, state(on), on) { turn(Part.Fit) }
        }
        add { Cell(R.drawable.ic_quality, R.string.quality, it, null, stringResource(model.quality.title)) { turn(Part.Quality) } }
        if (remote.displays.size > 1) add {
            Cell(R.drawable.ic_screens, R.string.screens, it, null, remote.displays.find { one -> one.id == remote.display }?.name.orEmpty()) { turn(Part.Screens) }
        }
    })
    Spacer(Modifier.size(8.dp))
    Cells(buildList {
        add { Line(if (view.enlarged) R.drawable.ic_whole else R.drawable.ic_fill, if (view.enlarged) R.string.whole else R.string.fill, it) { hands.fill() } }
        add {
            Line(R.drawable.ic_paste, R.string.paste, it) {
                hands.menu(false)
                paste(context, model, view)
            }
        }
        add { Line(R.drawable.ic_pc, R.string.open_pcs, it) { hands.pcs() } }
        if (remote.files) add { Line(R.drawable.ic_files, R.string.files, it) { hands.files() } }
        if (remote.helper != null) add { Line(R.drawable.ic_helper, R.string.helper, it) { hands.helper() } }
        add { Line(R.drawable.ic_check_sound, R.string.check, it) { hands.check() } }
        add { Line(R.drawable.ic_help, R.string.help, it, onClick = hands.help) }
        add { Line(R.drawable.ic_settings, R.string.settings, it, onClick = hands.settings) }
    })
    remote.road?.let {
        Text(stringResource(it.text, remote.name), Modifier.padding(14.dp, 8.dp, 14.dp, 0.dp), roles.secondary, style = MaterialTheme.typography.labelMedium)
    }
}

/** Two beside each other, three on a wide screen, or one if the letters are large or there is little room. */
@Composable
private fun Cells(all: List<@Composable (Modifier) -> Unit>) = BoxWithConstraints {
    val room = maxWidth / LocalDensity.current.fontScale.coerceAtLeast(1f)
    val columns = if (room < 260.dp) 1 else if (room < 480.dp) 2 else 3
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for (row in all.chunked(columns)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp)) {
            for (cell in row) cell(Modifier.weight(1f))
            repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
}

/** Something with a state. [on]: `null` if it opens more to choose from. */
@Composable
private fun Cell(@DrawableRes symbol: Int, @StringRes name: Int, modifier: Modifier, on: Boolean?, state: String, lit: Boolean = on == true, click: () -> Unit) {
    val feel = rememberBuzz()
    val press = {
        feel(Buzz.Tap)
        click()
    }
    val touch = if (on == null) Modifier.clickable(role = Role.Button, onClick = press) else Modifier.toggleable(on, role = Role.Switch) { press() }
    CellFace(symbol, stringResource(name), modifier, lit, state, touch)
}

@Composable
private fun CellFace(@DrawableRes symbol: Int, name: String, modifier: Modifier, on: Boolean, state: String, touch: Modifier) {
    val back by animateColorAsState(if (on) roles.primaryContainer else roles.surfaceContainerHighest, Motion.fade(), label = "cell")
    val ink = if (on) roles.onPrimaryContainer else roles.onSurface
    Row(
        modifier.clip(MaterialTheme.shapes.medium).background(back).then(touch).heightIn(min = 64.dp).padding(12.dp, 8.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        Symbol(symbol, ink, 20.dp)
        Column(Modifier.weight(1f)) {
            Text(name, color = ink, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelLarge)
            Text(
                state, color = if (on) ink else roles.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.labelMedium,
            )
        }
    }
}

/** Something that happens at once. */
@Composable
private fun Line(
    @DrawableRes symbol: Int, @StringRes name: Int, modifier: Modifier, back: Color = Color.Transparent, ink: Color = roles.onSurface, onClick: () -> Unit,
) = Row(
    modifier.clip(MaterialTheme.shapes.medium).background(back).clickable(role = Role.Button, onClick = onClick)
        .heightIn(min = 52.dp).padding(14.dp, 8.dp),
    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Symbol(symbol, ink, 20.dp)
    Text(stringResource(name), color = ink, style = MaterialTheme.typography.labelLarge)
}

/** One of many short ones, or `null` for the one that the PC chooses. */
@Composable
private fun <T : Any> Several(@StringRes title: Int, all: List<T>, chosen: T?, name: @Composable (T) -> String, choose: (T?) -> Unit) {
    if (all.isEmpty()) return
    val feel = rememberBuzz()
    Text(stringResource(title), Modifier.padding(16.dp, 12.dp, 16.dp, 6.dp), roles.secondary, style = MaterialTheme.typography.labelLarge)
    FlowRow(Modifier.fillMaxWidth().padding(horizontal = 12.dp).selectableGroup(), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
        for (one in listOf(null) + all) {
            val on = one == chosen
            Box(
                Modifier.clip(MaterialTheme.shapes.medium).background(if (on) roles.primary else roles.surfaceContainerHighest)
                    .selectable(on, role = Role.RadioButton) {
                        feel(Buzz.Tap)
                        choose(one)
                    }.heightIn(min = 48.dp).padding(14.dp, 8.dp),
                Alignment.Center,
            ) {
                Text(if (one == null) stringResource(R.string.fit_auto) else name(one), color = if (on) roles.onPrimary else roles.onSurface, style = MaterialTheme.typography.labelLarge)
            }
        }
    }
}

@Composable
private fun Head(@StringRes title: Int, back: () -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
    SymbolButton(R.drawable.ic_back, stringResource(R.string.back), back)
    Text(stringResource(title), Modifier.padding(start = 4.dp), style = MaterialTheme.typography.titleMedium)
}

/** One of several choices. */
@Composable
private fun Option(name: String, text: String, on: Boolean, choose: () -> Unit) = Row(
    Modifier.fillMaxWidth().clip(MaterialTheme.shapes.medium).selectable(on, role = Role.RadioButton, onClick = choose)
        .heightIn(min = 60.dp).padding(16.dp, 8.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Column(Modifier.weight(1f).padding(end = 8.dp)) {
        Text(name, style = MaterialTheme.typography.bodyLarge)
        Text(text, color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    }
    if (on) Symbol(R.drawable.ic_check, roles.primary, 20.dp)
}
