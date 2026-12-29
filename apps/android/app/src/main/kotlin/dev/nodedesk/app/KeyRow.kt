package dev.nodedesk.app

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlin.math.abs

/** So far down the row is pulled to close the keyboard, in dp. */
private const val PULL = 24f

/** A finger that went this way over the keys wants the keyboard to close. Sideways it looks for another key. In dp. */
fun closes(across: Float, down: Float) = down >= PULL && down > 2 * abs(across)

/**
 * The keys of a PC that the keyboard below lacks, and at the right end the one that closes the keyboard. That one
 * never scrolls away. Pulling the row down closes the keyboard too. [LocalSkin] makes the keys see-through.
 */
@Composable
fun KeyRow(view: RemoteView, extras: Set<Extra>, modifier: Modifier) {
    val feel = rememberBuzz()
    val work = { work: () -> Unit ->
        feel(Buzz.Key)
        view.writer.forget()
        work()
    }
    val hide = { view.type(false) }
    val pull = Modifier.pointerInput(view) {
        awaitEachGesture {
            val start = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial).position
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val finger = event.changes.singleOrNull()?.takeIf { it.pressed } ?: break
                val way = finger.position - start
                if (closes(way.x / density, way.y / density)) {
                    // Nothing of this touch may still press a key.
                    event.changes.forEach { it.consume() }
                    hide()
                    break
                }
            }
        }
    }
    val back = if (LocalSkin.current == null) Modifier.background(roles.surfaceContainerLow) else Modifier
    Row(
        modifier.fillMaxWidth().then(back).pointerInput(Unit) { detectTapGestures {} }.then(pull),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Keys(view.keys, extras, work, Modifier.weight(1f))
        Face(
            stringResource(R.string.keyboard_hide), Modifier.clickable(role = Role.Button) { feel(Buzz.Tap); hide() },
            roles.secondaryContainer, Modifier.padding(horizontal = 6.dp),
        ) { Sign(R.drawable.ic_hide_keyboard, roles.onSecondaryContainer) }
    }
}

@Composable
private fun Keys(keys: ExtraKeys, extras: Set<Extra>, work: (() -> Unit) -> Unit, modifier: Modifier) {
    val press = { vk: Int -> { work { keys.press(vk) } } }
    val arrow = @Composable { symbol: Int, name: Int, vk: Int -> ArrowKey(symbol, name, press(vk), { work { keys.step(vk) } }, keys::free) }
    val scroll = rememberScrollState()
    Row(
        modifier.fadeEnds(scroll).horizontalScroll(scroll).padding(6.dp, if (LocalSkin.current == null) 4.dp else 2.dp),
        Arrangement.spacedBy(6.dp),
    ) {
        for (extra in Extra.entries.filter { it in extras }) when {
            extra == Extra.Arrows -> {
                arrow(R.drawable.ic_left, R.string.key_left, Vk.LEFT)
                arrow(R.drawable.ic_up, R.string.key_up, Vk.UP)
                arrow(R.drawable.ic_down, R.string.key_down, Vk.DOWN)
                arrow(R.drawable.ic_right, R.string.key_right, Vk.RIGHT)
            }
            extra == Extra.F -> for (n in 1..12) {
                val name = stringResource(R.string.key_f, "$n")
                Face(name, Modifier.clickable(role = Role.Button, onClick = press(Vk.F1 + n - 1))) { Name(name) }
            }
            extra.held -> extra.vks.first().let { vk -> HeldKey(extra.short, extra.long, vk in keys.held) { work { keys.hold(vk) } } }
            extra.vks.size == 1 -> Key(extra.short, extra.long, press(extra.vks.first()))
            else -> Key(extra.short, extra.long) { work { keys.together(*extra.vks) } }
        }
    }
}

/** Shows that there are more keys at the sides. */
private fun Modifier.fadeEnds(scroll: ScrollState) = graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen).drawWithContent {
    drawContent()
    val width = 40.dp.toPx()
    val left = Brush.horizontalGradient(listOf(Color.Transparent, Color.Black), 0f, width)
    val right = Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), size.width - width, size.width)
    // Only as much of the keys stays as there is of the black.
    if (scroll.canScrollBackward) drawRect(left, size = size.copy(width = width), blendMode = BlendMode.DstIn)
    if (scroll.canScrollForward) drawRect(right, Offset(size.width - width, 0f), blendMode = BlendMode.DstIn)
}

@Composable
private fun Key(@StringRes short: Int, @StringRes long: Int, press: () -> Unit) =
    Face(stringResource(long), Modifier.clickable(role = Role.Button, onClick = press)) { Name(stringResource(short)) }

/** It stays down until the next key. */
@Composable
private fun HeldKey(@StringRes short: Int, @StringRes long: Int, held: Boolean, press: () -> Unit) =
    Face(stringResource(long), Modifier.toggleable(held, role = Role.Switch) { press() }, if (held) roles.primary else roles.surfaceContainerHigh, on = held) {
        Name(stringResource(short), if (held) roles.onPrimary else roles.onSurface, held)
    }

/** It repeats while it is held, like on a real keyboard. */
@Composable
private fun ArrowKey(@DrawableRes symbol: Int, @StringRes name: Int, press: () -> Unit, step: () -> Unit, done: () -> Unit) {
    val touches = remember { MutableInteractionSource() }
    val down by touches.collectIsPressedAsState()
    var repeats by remember { mutableStateOf(false) }
    LaunchedEffect(down, repeats) {
        if (repeats && !down) {
            repeats = false
            done()
        }
        while (repeats) {
            step()
            delay(50)
        }
    }
    val clicks = Modifier.combinedClickable(touches, ripple(), role = Role.Button, onLongClick = { repeats = true }, hapticFeedbackEnabled = false, onClick = press)
    Face(stringResource(name), clicks) { Sign(symbol, size = 20.dp) }
}

/** [on]: its colour says something, so it is never see-through. */
@Composable
private fun Face(
    name: String, modifier: Modifier, color: Color = roles.surfaceContainerHigh, outside: Modifier = Modifier, on: Boolean = false, content: @Composable () -> Unit,
) {
    val skin = LocalSkin.current
    val (back, height) = if (skin == null) Modifier.background(color) to 48.dp else Modifier.plate(skin.through, color.takeIf { on }) to skin.height - 4.dp
    Box(
        outside.clip(if (skin == null) MaterialTheme.shapes.small else RoundedCornerShape(8.dp)).then(back).then(modifier).semantics { contentDescription = name }
            .heightIn(min = height).widthIn(min = 48.dp).padding(horizontal = 12.dp),
        Alignment.Center,
    ) { content() }
}

@Composable
private fun Name(text: String, color: Color = roles.onSurface, on: Boolean = false) =
    if (LocalSkin.current != null && !on) Edged(text, 14.dp)
    else Text(text, Modifier.clearAndSetSemantics {}, color, style = MaterialTheme.typography.labelMedium)

@Composable
private fun Sign(@DrawableRes symbol: Int, color: Color = roles.onSurface, size: Dp = 24.dp) =
    if (LocalSkin.current == null) Symbol(symbol, color, size) else Edged(symbol, 20.dp)
