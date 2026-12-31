package dev.nodedesk.app

import android.os.SystemClock
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.changedToDownIgnoreConsumed
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/** On a tablet thumbs would not reach the middle of a wider one. In dp. */
private const val WIDEST = 720

/** A finger can choose an accent of this width, in dp. */
private const val ACCENT = 36

/** So thick is the dark edge around a letter, in dp. */
private const val RIM = 1.5f

/** The keys are see-through: how much, and how high a row is. */
class Skin(val through: Float, val height: Dp)

/** `null` for keys above the phone's keyboard, which are solid. */
val LocalSkin = compositionLocalOf<Skin?> { null }

/**
 * NodeDesk's own keyboard, with the row of extra keys on top. It lies on the picture, which stays where it is. No touch
 * goes through it to the PC, also not between two keys. Below the fold it lies on nothing, and then it is solid and its
 * rows are so [high].
 */
@Composable
fun SeeThrough(view: RemoteView, choices: Choices, modifier: Modifier, high: Dp? = null) {
    val feel by rememberUpdatedState(rememberBuzz())
    val typist = remember(view, choices.alphabet) { Typist(choices.alphabet, choices.feel.hold, view.keys) { feel(it) } }
    val skin = if (high != null) Skin(0f, high) else Skin(choices.through, rowHeight(LocalWindowInfo.current.containerDpSize.height.value).dp)
    val name = stringResource(if (high != null) R.string.keyboard else R.string.which_through)
    CompositionLocalProvider(LocalSkin provides skin) {
        Column(
            modifier.widthIn(max = WIDEST.dp).fillMaxWidth().semantics { paneTitle = name }.pointerInput(Unit) { detectTapGestures {} }
                .background(Clear.back(skin.through), RoundedCornerShape(topStart = 12.dp, topEnd = 12.dp)).padding(bottom = UNDER.dp),
        ) {
            KeyRow(view, choices.extras, Modifier)
            Caps(typist, skin)
        }
    }
}

@Composable
private fun Caps(typist: Typist, skin: Skin) {
    val busy by remember(typist) { derivedStateOf { typist.fingers.isNotEmpty() } }
    LaunchedEffect(typist, busy) { while (busy) withFrameNanos { typist.pass(SystemClock.uptimeMillis()) } }
    val measurer = rememberTextMeasurer(32)
    val style = lettering(size(skin, 26, 0.6f))
    val (chosen, ink) = roles.primary to roles.onPrimary
    val caps = typist.caps
    Layout(
        { for (cap in caps) CapKey(typist, cap, skin) },
        Modifier.fillMaxWidth().height(skin.height * LETTER_ROWS).pointerInput(typist) { hear(typist) }.drawWithContent {
            drawContent()
            for (finger in typist.fingers.values) above(typist, finger, measurer, style, chosen, ink)
        },
    ) { keys, room ->
        val (width, height) = room.maxWidth to room.maxHeight / LETTER_ROWS
        val all = keys.zip(caps) { key, cap ->
            val left = (cap.left * width).roundToInt()
            Triple(key.measure(Constraints.fixed((cap.right * width).roundToInt() - left, height)), left, cap.row * height)
        }
        layout(width, room.maxHeight) { for ((key, left, top) in all) key.place(left, top) }
    }
}

private suspend fun PointerInputScope.hear(typist: Typist) {
    awaitPointerEventScope {
        while (true) for (finger in awaitPointerEvent().changes) {
            typist.least = ACCENT.dp.toPx() / size.width
            val (id, now) = finger.id.value to finger.uptimeMillis
            val (x, y) = finger.position.x / size.width to finger.position.y / size.height * LETTER_ROWS
            when {
                finger.changedToDownIgnoreConsumed() -> typist.down(id, x, y, now)
                // Nobody has used it up before, so the system took the touch away.
                finger.isConsumed -> typist.cancel()
                finger.changedToUpIgnoreConsumed() -> typist.up(id, now)
                finger.pressed -> typist.move(id, x, y, now)
            }
            finger.consume()
        }
    }
}

/** The finger hides its key, so what it writes stands above it, or the accents that it can choose. */
private fun DrawScope.above(typist: Typist, finger: Finger, measurer: TextMeasurer, style: TextStyle, chosen: Color, ink: Color) {
    val use = finger.cap.use
    if (finger.done || use !is Use.Write) return
    val fan = finger.fan ?: fan(finger.cap, listOf(typist.writes(use.sign)), typist.least)
    val high = size.height / LETTER_ROWS
    val cell = Size(fan.width * size.width, high)
    val round = CornerRadius(8.dp.toPx())
    val top = (finger.cap.row - 1) * high
    val lefts = fan.all.indices.map { fan.left(it) * size.width }
    drawRoundRect(Clear.bubble, Offset(lefts.min(), top), Size(cell.width * lefts.size, high), round)
    for ((n, left) in lefts.withIndex()) {
        val on = finger.fan != null && n == finger.chosen
        if (on) drawRoundRect(chosen, Offset(left, top), cell, round)
        val text = measurer.measure(fan.all[n], style)
        drawText(text, if (on) ink else Clear.ink, Offset(left + (cell.width - text.size.width) / 2, top + (high - text.size.height) / 2))
    }
}

@Composable
private fun CapKey(typist: Typist, cap: Cap, skin: Skin) {
    val use = cap.use
    val on = use == Use.Shift && typist.shift != Shift.Off
    val (name, face) = when (use) {
        is Use.Write -> typist.writes(use.sign).let { said(it) to it }
        is Use.Turn -> when {
            use.to == Side.Letters -> stringResource(R.string.keys_letters) to stringResource(R.string.keys_abc)
            use.to == Side.Signs -> stringResource(R.string.keys_signs_long) to stringResource(R.string.keys_signs)
            else -> stringResource(R.string.keys_more_signs_long) to stringResource(R.string.keys_more_signs)
        }
        Use.Shift -> stringResource(R.string.key_shift) to null
        Use.Delete -> stringResource(R.string.key_backspace) to null
        Use.Space -> stringResource(R.string.key_space).let { it to it }
        Use.Enter -> stringResource(R.string.key_enter) to null
    }
    // A screen reader taps and cannot hold, so it finds the accents in its own menu.
    val more = typist.more(use).map { sign -> CustomAccessibilityAction(said(sign)) { typist.write(sign); true } }
    val state = stringResource(
        when (typist.shift) {
            Shift.Off -> R.string.off_short
            Shift.Once -> R.string.shift_once
            Shift.Locked -> R.string.shift_locked
        },
    )
    val lock = stringResource(R.string.shift_lock)
    val spoken = Modifier.semantics {
        role = Role.Button
        contentDescription = name
        onClick { typist.tap(use, SystemClock.uptimeMillis()); true }
        if (more.isNotEmpty()) customActions = more
        if (use == Use.Shift) {
            stateDescription = state
            onLongClick(lock) { typist.lock(); true }
        }
    }
    Box(
        spoken.padding(2.dp).plate(skin.through, roles.primary.takeIf { on }) { typist.fingers.values.any { !it.done && it.cap == cap } }, Alignment.Center,
    ) {
        val symbol = when (use) {
            Use.Shift -> if (typist.shift == Shift.Locked) R.drawable.ic_shift_locked else R.drawable.ic_shift
            Use.Delete -> R.drawable.ic_delete
            Use.Enter -> R.drawable.ic_enter
            else -> null
        }
        if (face != null) Edged(face, if (use is Use.Write) size(skin, 22, 0.52f) else size(skin, 14, 0.34f))
        else if (symbol != null) size(skin, 22, 0.52f).let { if (on) Symbol(symbol, roles.onPrimary, it) else Edged(symbol, it) }
    }
}

/** What a screen reader says for a letter or a sign. */
@Composable
private fun said(sign: String) = SIGN_NAMES[sign]?.let { stringResource(it) } ?: sign

/** Letters of so many sp, as long as they are not higher than this [part] of a row. */
@Composable
private fun size(skin: Skin, sp: Int, part: Float) = with(LocalDensity.current) { min(sp.sp.toDp(), skin.height * part) }

@Composable
private fun lettering(size: Dp) =
    MaterialTheme.typography.labelLarge.copy(fontSize = with(LocalDensity.current) { size.toSp() }, lineHeight = TextUnit.Unspecified)

/** What a key is on: as faint as the person wants it, brighter with a finger on it, or in the [solid] colour of something that is on. */
fun Modifier.plate(through: Float, solid: Color? = null, pressed: () -> Boolean = { false }) = drawBehind {
    val round = CornerRadius(8.dp.toPx())
    drawRoundRect(solid ?: if (pressed()) Clear.pressed else Clear.key(through), cornerRadius = round)
    if (solid == null) drawRoundRect(Clear.line, cornerRadius = round, style = Stroke(1.dp.toPx()))
}

/** A text that can be read on any picture, because it has an edge. Screen readers get its name from the key around it. */
@Composable
fun Edged(text: String, size: Dp) {
    val measurer = rememberTextMeasurer()
    val style = lettering(size)
    val words = remember(measurer, text, style) { measurer.measure(text, style, maxLines = 1, softWrap = false) }
    val room = with(LocalDensity.current) { Modifier.size(words.size.width.toDp(), words.size.height.toDp()) }
    Spacer(room.drawBehind { edged(words, Offset((this.size.width - words.size.width) / 2, (this.size.height - words.size.height) / 2)) })
}

private fun DrawScope.edged(words: TextLayoutResult, at: Offset) {
    drawText(words, Clear.edge, at, drawStyle = Stroke((2 * RIM).dp.toPx(), join = StrokeJoin.Round))
    drawText(words, Clear.ink, at, drawStyle = Fill)
}

/** A symbol with the same edge: it is drawn in the dark colour all around its place first. */
@Composable
fun Edged(@DrawableRes id: Int, size: Dp) {
    val symbol = painterResource(id)
    Spacer(
        Modifier.size(size).drawBehind {
            fun draw(color: Color) = with(symbol) { draw(this@drawBehind.size, colorFilter = ColorFilter.tint(color)) }
            for (n in 0 until 8) (n * PI.toFloat() / 4).let { translate(cos(it) * RIM.dp.toPx(), sin(it) * RIM.dp.toPx()) { draw(Clear.edge) } }
            draw(Clear.ink)
        },
    )
}

/** Which keyboard opens for a field for text, and how the see-through one looks. */
fun Rows.whichKeyboard(choices: Choices, text: Texts) {
    choice(
        text(R.string.set_which),
        all = listOf(
            Choice(KeyboardKind.Phone, text(R.string.which_phone), text(R.string.which_phone_text)),
            Choice(KeyboardKind.SeeThrough, text(R.string.which_through), text(R.string.which_through_text)),
        ),
        chosen = choices.keyboard,
    ) { choices.keyboard = it }
    if (choices.keyboard != KeyboardKind.SeeThrough) return
    slider(text(R.string.set_through), text(R.string.set_through_text), choices.through, THROUGH, 0.05f, { "${(it * 100).roundToInt()} %" }) { choices.through = it }
    row { shape -> Surface(Modifier.fillMaxWidth(), shape, roles.surfaceContainer) { Sample(choices.through, choices.alphabet) } }
    choice(text(R.string.set_alphabet), all = Alphabet.entries.map { Choice(it, text(it.title)) }, chosen = choices.alphabet) { choices.alphabet = it }
}

/** A few keys on something colourful. They only show the look, so a screen reader does not find them. */
@Composable
private fun Sample(through: Float, alphabet: Alphabet) = Box(
    Modifier.clearAndSetSemantics {}.padding(16.dp).widthIn(max = 480.dp).fillMaxWidth().clip(MaterialTheme.shapes.medium)
        .background(Brush.horizontalGradient(Clear.sample)).background(Clear.back(through)).padding(8.dp, 16.dp),
) {
    Row(Modifier.fillMaxWidth().height(48.dp), Arrangement.spacedBy(4.dp)) {
        for (letter in alphabet.rows[1].take(7)) Box(Modifier.weight(1f).fillMaxHeight().plate(through), Alignment.Center) { Edged("$letter", 22.dp) }
    }
}
