package dev.nodedesk.app

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateIntOffsetAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.coerceAtMost
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlin.math.roundToInt

private val ROUND = 52.dp

private enum class Part { Main, Quality, Screens }

/** The round button that opens the toolbar, and the toolbar. */
@Composable
fun Toolbar(
    model: Model, remote: Remote, view: RemoteView, open: Boolean, modifier: Modifier, show: (Boolean) -> Unit,
    choose: () -> Unit, speak: () -> Unit, help: () -> Unit,
) = BoxWithConstraints(modifier.fillMaxSize().padding(8.dp)) {
    val lying = maxWidth > maxHeight
    val right = model.choices.buttonRight
    // Larger letters need more room.
    val letters = LocalDensity.current.fontScale.coerceAtLeast(1f)
    val width = if (lying) 256.dp * letters else 460.dp
    val columns = ((width.coerceAtMost(maxWidth) - 16.dp) / (78.dp * letters)).toInt().coerceIn(1, 4)
    if (open) {
        // A touch beside the toolbar closes it and does not reach the PC.
        Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures(onPress = { show(false) }) })
    } else if (maxHeight >= ROUND) { // In a phone that lies, a keyboard with large letters may need the place.
        RoundButton(model.choices, view, constraints.maxWidth, constraints.maxHeight) { show(true) }
    }
    val corner = if (!lying) Alignment.BottomCenter else if (right) Alignment.CenterEnd else Alignment.CenterStart
    AnimatedVisibility(open, Modifier.align(corner), enter = fadeIn() + scaleIn(initialScale = 0.95f), exit = fadeOut() + scaleOut(targetScale = 0.95f)) {
        Box {
            Panel(model, remote, view, width, columns, { show(false) }, choose, speak, help)
            // While it fades away it takes no more taps, and lets none through to the PC.
            if (!open) Box(Modifier.matchParentSize().pointerInput(Unit) { detectTapGestures {} })
        }
    }
}

/**
 * It can be dragged out of the way, sticks to the nearest side and fades when it is not used. It fades even more
 * when the pointer is below it, so that the person sees what a tap would hit. It also shows that the next tap is a
 * right click.
 */
@Composable
private fun RoundButton(choices: Choices, view: RemoteView, width: Int, height: Int, click: () -> Unit) {
    val pixels = with(LocalDensity.current) { ROUND.roundToPx() }
    val room = Offset((width - pixels).coerceAtLeast(0).toFloat(), (height - pixels).coerceAtLeast(0).toFloat())
    val home by rememberUpdatedState(Offset(if (choices.buttonRight) room.x else 0f, choices.buttonDown * room.y))
    var held by remember { mutableStateOf<Offset?>(null) }
    var touched by remember { mutableIntStateOf(0) }
    var faded by remember { mutableStateOf(false) }
    LaunchedEffect(touched) {
        faded = false
        delay(2_500)
        faded = true
    }
    val at = held ?: home
    val place by animateIntOffsetAsState(
        IntOffset(at.x.roundToInt(), at.y.roundToInt()), if (held == null) spring() else snap(),
    )
    val alpha by animateFloatAsState(
        if (held != null) 1f else if (view.hidden) 0.15f else if (faded && !view.rightNext) 0.45f else 1f,
    )
    Box(
        // A drag of the button must not be the system's gesture for going back.
        Modifier.offset { place }.size(ROUND)
            .onGloballyPositioned { it.boundsInRoot().run { view.button = dev.nodedesk.app.Box(left, top, right, bottom) } }
            .systemGestureExclusion().alpha(alpha).clip(CircleShape)
            .background(Card).border(1.dp, Quiet.copy(alpha = 0.6f), CircleShape)
            .pointerInput(room) {
                detectDragGestures(
                    { held = home },
                    {
                        held?.let { choices.button(it.x > room.x / 2, if (room.y > 0) it.y / room.y else 0f) }
                        held = null
                        touched++
                    },
                    { held = null },
                ) { _, way -> held = held?.let { Offset((it.x + way.x).coerceIn(0f, room.x), (it.y + way.y).coerceIn(0f, room.y)) } }
            }
            .clickable(role = Role.Button, onClick = click),
        Alignment.Center,
    ) {
        val (symbol, color) = if (view.rightNext) R.drawable.ic_right_click to Accent else R.drawable.ic_menu to Ink
        Symbol(symbol, color, label = stringResource(R.string.toolbar_open))
    }
}

@Composable
private fun Panel(
    model: Model, remote: Remote, view: RemoteView, width: Dp, columns: Int, close: () -> Unit,
    choose: () -> Unit, speak: () -> Unit, help: () -> Unit,
) {
    var part by remember { mutableStateOf(Part.Main) }
    val patience = LocalAccessibilityManager.current?.calculateRecommendedTimeoutMillis(10_000, containsControls = true) ?: 10_000
    var touched by remember { mutableStateOf(false) }
    // It closes when nobody has touched it for a while.
    LaunchedEffect(part, touched) {
        if (touched) return@LaunchedEffect
        delay(patience)
        close()
    }
    val fingers = Modifier.pointerInput(Unit) {
        awaitPointerEventScope {
            while (true) touched = awaitPointerEvent(PointerEventPass.Initial).changes.any { it.pressed }
        }
    }
    Surface(Modifier.widthIn(max = width).fillMaxWidth().then(fingers), Corners, Card, border = Edge) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(8.dp)) {
            when (part) {
                Part.Main -> Main(model, remote, view, columns, close, choose, speak, help) { part = it }
                Part.Quality -> {
                    Head(R.string.quality) { part = Part.Main }
                    for (level in Quality.entries) {
                        val (name, text) = when (level) {
                            Quality.Auto -> R.string.quality_auto to R.string.quality_auto_text
                            Quality.Saver -> R.string.quality_saver to R.string.quality_saver_text
                            Quality.Sharp -> R.string.quality_sharp to R.string.quality_sharp_text
                        }
                        Option(stringResource(name), stringResource(text), model.choices.quality == level) {
                            model.quality(level)
                            close()
                        }
                    }
                }
                Part.Screens -> {
                    Head(R.string.screens) { part = Part.Main }
                    for (display in remote.displays) {
                        val size = stringResource(R.string.screen_size, display.width, display.height)
                        Option(display.name, size, display.id == remote.display) {
                            model.show(display)
                            view.writer.forget()
                            close()
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Main(
    model: Model, remote: Remote, view: RemoteView, room: Int, close: () -> Unit, choose: () -> Unit,
    speak: () -> Unit, help: () -> Unit, turn: (Part) -> Unit,
) {
    val context = LocalContext.current
    val choices = model.choices
    Row(Modifier.fillMaxWidth().padding(bottom = 8.dp).background(Background, RoundedCornerShape(12.dp)).padding(4.dp)) {
        for (touchpad in listOf(false, true)) {
            val on = choices.touchpad == touchpad
            val color = if (on) OnAccent else Ink
            Row(
                Modifier.weight(1f).heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp)).background(if (on) Accent else Color.Transparent)
                    .selectable(on, role = Role.RadioButton) {
                        choices.touchpad(touchpad)
                        if (choices.newToFingers()) help() else {
                            model.notice = if (touchpad) R.string.notice_touchpad else R.string.notice_touch
                            close()
                        }
                    }.padding(6.dp),
                Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
            ) {
                Symbol(if (touchpad) R.drawable.ic_touchpad else R.drawable.ic_touch, color, 20.dp)
                Text(stringResource(if (touchpad) R.string.touchpad else R.string.touch), color = color, style = MaterialTheme.typography.labelMedium)
            }
        }
    }
    val tiles = buildList<@Composable (Modifier) -> Unit> {
        add { ToolTile(R.drawable.ic_keyboard, R.string.keyboard, it) { close(); view.type(!view.typing) } }
        add {
            val on = view.rightNext
            val switch = it.toggleable(on, role = Role.Switch) { on ->
                view.rightNext(on)
                model.notice = R.string.notice_right_click.takeIf { on }
                close()
            }
            Tool(R.drawable.ic_right_click, R.string.right_click, switch, if (on) Accent else Ink)
        }
        add { ToolTile(R.drawable.ic_paste, R.string.paste, it) { close(); model.notice = paste(context, model, view) } }
        if (remote.files) add { ToolTile(R.drawable.ic_files, R.string.files, it) { close(); choose() } }
        if (remote.helper != null) add { ToolTile(R.drawable.ic_helper, R.string.helper, it) { close(); view.type(false); remote.helperOpen = true } }
        if (remote.microphone) add {
            val on = remote.mic != Mic.Off
            val switch = it.toggleable(on, role = Role.Switch) { on ->
                close()
                if (on) speak() else model.microphone(false)
            }
            Tool(R.drawable.ic_speak, R.string.microphone, switch, if (on) Accent else Ink)
        }
        add { ToolTile(R.drawable.ic_quality, R.string.quality, it) { turn(Part.Quality) } }
        if (remote.displays.size > 1) add { ToolTile(R.drawable.ic_screens, R.string.screens, it) { turn(Part.Screens) } }
        add {
            val on = choices.sound
            val sound = stringResource(R.string.sound)
            val switch = it.toggleable(on, role = Role.Switch) { on -> model.sound(on) }.semantics { contentDescription = sound }
            Tool(if (on) R.drawable.ic_sound_on else R.drawable.ic_sound_off, if (on) R.string.sound_on else R.string.sound_off, switch, if (on) Accent else Ink)
        }
        add { ToolTile(R.drawable.ic_help, R.string.help, it, help) }
        add { ToolTile(R.drawable.ic_leave, R.string.leave, it, model::leave) }
    }
    val columns = room.coerceAtMost(if (tiles.size > 6) 4 else 3)
    // Leaving is always in the corner.
    val gap = List((columns - tiles.size % columns) % columns) { @Composable { space: Modifier -> Box(space) } }
    for (row in (tiles.dropLast(1) + gap + tiles.last()).chunked(columns)) Row(Modifier.fillMaxWidth()) {
        for (tile in row) tile(Modifier.weight(1f))
    }
}

@Composable
private fun ToolTile(@DrawableRes symbol: Int, @StringRes text: Int, modifier: Modifier, onClick: () -> Unit) =
    Tool(symbol, text, modifier.clickable(role = Role.Button, onClick = onClick))

@Composable
private fun Tool(@DrawableRes symbol: Int, @StringRes text: Int, modifier: Modifier, tint: Color = Ink) = Column(
    Modifier.clip(RoundedCornerShape(12.dp)).then(modifier).heightIn(min = 72.dp).padding(4.dp, 12.dp),
    Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally,
) {
    Symbol(symbol, tint)
    Text(stringResource(text), color = Quiet, textAlign = TextAlign.Center, style = MaterialTheme.typography.labelMedium)
}

@Composable
private fun Head(@StringRes title: Int, back: () -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
    SymbolButton(R.drawable.ic_back, stringResource(R.string.back), back)
    Text(stringResource(title), Modifier.padding(start = 4.dp), style = MaterialTheme.typography.titleMedium)
}

/** One of several choices. */
@Composable
private fun Option(name: String, text: String, on: Boolean, choose: () -> Unit) = Row(
    Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).selectable(on, role = Role.RadioButton, onClick = choose)
        .heightIn(min = 60.dp).padding(16.dp, 8.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Column(Modifier.weight(1f).padding(end = 8.dp)) {
        Text(name, style = MaterialTheme.typography.bodyLarge)
        Text(text, color = Quiet, style = MaterialTheme.typography.bodyMedium)
    }
    if (on) Symbol(R.drawable.ic_check, Accent, 20.dp)
}
