package dev.nodedesk.app

import android.view.HapticFeedbackConstants
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/** The keys of a PC that the phone's keyboard lacks. */
@Composable
fun KeyRow(view: RemoteView, modifier: Modifier) {
    val phone = LocalView.current
    val keys = view.keys
    val feel = { work: () -> Unit ->
        phone.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        view.writer.forget()
        work()
    }
    val press = { vk: Int -> { feel { keys.press(vk) } } }
    val together = { first: Int, second: Int -> { feel { keys.together(first, second) } } }
    val arrow = @Composable { symbol: Int, name: Int, vk: Int -> ArrowKey(symbol, name, press(vk), { feel { keys.step(vk) } }, keys::free) }
    val scroll = rememberScrollState()
    Row(
        modifier.fillMaxWidth().background(Background).pointerInput(Unit) { detectTapGestures {} }
            .fadeEnds(scroll).horizontalScroll(scroll).padding(6.dp, 4.dp),
        Arrangement.spacedBy(6.dp),
    ) {
        Key(R.string.key_esc, R.string.key_esc_long, press(Vk.ESC))
        Key(R.string.key_tab, R.string.key_tab, press(Vk.TAB))
        HeldKey(R.string.key_ctrl, R.string.key_ctrl_long, Vk.CTRL in keys.held) { feel { keys.hold(Vk.CTRL) } }
        HeldKey(R.string.key_alt, R.string.key_alt_long, Vk.ALT in keys.held) { feel { keys.hold(Vk.ALT) } }
        HeldKey(R.string.key_shift, R.string.key_shift_long, Vk.SHIFT in keys.held) { feel { keys.hold(Vk.SHIFT) } }
        HeldKey(R.string.key_win, R.string.key_win_long, Vk.WIN in keys.held) { feel { keys.hold(Vk.WIN) } }
        arrow(R.drawable.ic_left, R.string.key_left, Vk.LEFT)
        arrow(R.drawable.ic_up, R.string.key_up, Vk.UP)
        arrow(R.drawable.ic_down, R.string.key_down, Vk.DOWN)
        arrow(R.drawable.ic_right, R.string.key_right, Vk.RIGHT)
        Key(R.string.key_copy, R.string.key_copy_long, together(Vk.CTRL, 'C'.code))
        Key(R.string.key_paste, R.string.key_paste_long, together(Vk.CTRL, 'V'.code))
        Key(R.string.key_undo, R.string.key_undo_long, together(Vk.CTRL, 'Z'.code))
        Key(R.string.key_switch, R.string.key_switch_long, together(Vk.ALT, Vk.TAB))
        Key(R.string.key_desktop, R.string.key_desktop_long, together(Vk.WIN, 'D'.code))
        Key(R.string.key_delete, R.string.key_delete_long, press(Vk.DELETE))
        Key(R.string.key_home, R.string.key_home, press(Vk.HOME))
        Key(R.string.key_end, R.string.key_end, press(Vk.END))
        Key(R.string.key_page_up, R.string.key_page_up_long, press(Vk.PAGE_UP))
        Key(R.string.key_page_down, R.string.key_page_down_long, press(Vk.PAGE_DOWN))
        for (n in 1..12) {
            val name = stringResource(R.string.key_f, n)
            Face(name, Modifier.clickable(role = Role.Button, onClick = press(Vk.F1 + n - 1))) { Name(name) }
        }
    }
}

/** Shows that there are more keys at the sides. */
private fun Modifier.fadeEnds(scroll: ScrollState) = drawWithContent {
    drawContent()
    val width = 40.dp.toPx()
    val left = Brush.horizontalGradient(listOf(Background, Color.Transparent), 0f, width)
    val right = Brush.horizontalGradient(listOf(Color.Transparent, Background), size.width - width, size.width)
    if (scroll.canScrollBackward) drawRect(left, size = size.copy(width = width))
    if (scroll.canScrollForward) drawRect(right, Offset(size.width - width, 0f))
}

@Composable
private fun Key(@StringRes short: Int, @StringRes long: Int, press: () -> Unit) =
    Face(stringResource(long), Modifier.clickable(role = Role.Button, onClick = press)) { Name(stringResource(short)) }

/** It stays down until the next key. */
@Composable
private fun HeldKey(@StringRes short: Int, @StringRes long: Int, held: Boolean, press: () -> Unit) =
    Face(stringResource(long), Modifier.toggleable(held, role = Role.Switch) { press() }, if (held) Accent else Card) {
        Name(stringResource(short), if (held) OnAccent else Ink)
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
    val clicks = Modifier.combinedClickable(touches, ripple(), role = Role.Button, onLongClick = { repeats = true }, onClick = press)
    Face(stringResource(name), clicks) { Symbol(symbol, size = 20.dp) }
}

@Composable
private fun Face(name: String, modifier: Modifier, color: Color = Card, content: @Composable () -> Unit) = Box(
    Modifier.clip(RoundedCornerShape(10.dp)).background(color).then(modifier).semantics { contentDescription = name }
        .heightIn(min = 48.dp).widthIn(min = 48.dp).padding(horizontal = 12.dp),
    Alignment.Center,
) { content() }

@Composable
private fun Name(text: String, color: Color = Ink) =
    Text(text, Modifier.clearAndSetSemantics {}, color, style = MaterialTheme.typography.labelMedium)
