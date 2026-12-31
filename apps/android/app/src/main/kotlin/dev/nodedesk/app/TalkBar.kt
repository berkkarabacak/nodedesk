package dev.nodedesk.app

import androidx.annotation.StringRes
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.size
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.res.painterResource
import kotlinx.coroutines.delay
import java.util.Locale

/** So many letters of what was said last fit into the bar. */
private const val LAST_LETTERS = 120

/** The end of a long text, from the beginning of a word on. */
fun lastWords(text: String, most: Int = LAST_LETTERS): String =
    if (text.length <= most) text else "… " + text.takeLast(most).let { it.substringAfter(' ', it) }

/** The languages of this phone, for speaking. */
@Composable
fun rememberTongues(): List<Locale> = LocalConfiguration.current.locales.let { all -> tongues(List(all.size()) { all[it] }) }

/** What the person has chosen to speak. `null` if there is nothing to choose, and then the phone decides. */
fun chosen(all: List<Locale>, saved: String): Locale? = if (all.size < 2) null else all.find { it.language == saved } ?: all.first()

/** A new line of a [Wave] comes so often, in milliseconds. */
private const val STEP = 70L

/** How loud it was in the last seconds, with the present at the right end. [level]: from 0 to 1. */
@Composable
fun Wave(level: () -> Float, modifier: Modifier = Modifier, color: Color = States.microphone.color, high: Dp = 36.dp) {
    val now by rememberUpdatedState(level)
    val past = remember { FloatArray(160) }
    var newest by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) {
        while (true) {
            newest = (newest + 1) % past.size
            past[newest] = now().coerceIn(0f, 1f)
            delay(STEP)
        }
    }
    val quiet = roles.outline
    Spacer(modifier.fillMaxWidth().height(high).drawBehind {
        val wide = 3.dp.toPx()
        val step = 6.dp.toPx()
        for (back in 0 until (size.width / step).toInt().coerceAtMost(past.size - 1)) {
            val loud = past[(newest - back + past.size) % past.size]
            val tall = (size.height * loud).coerceAtLeast(wide)
            val x = size.width - wide - back * step
            // It fades towards the past.
            val seen = 1f - 0.7f * back * step / size.width
            drawRoundRect(if (loud < 0.06f) quiet else color, Offset(x, (size.height - tall) / 2), Size(wide, tall), CornerRadius(wide / 2), alpha = seen)
        }
    })
}

/** As long as the phone listens, this says so, and shows what it has understood. What is certain is typed on the PC. */
@Composable
fun TalkBar(model: Model, remote: Remote, enter: () -> Unit) {
    val talk = model.talk
    val tongues = rememberTongues()
    val tongue = chosen(tongues, model.choices.tongue)
    val said: @Composable (Int) -> Unit = { lines ->
        val hint = if (talk.ready) stringResource(R.string.talk_hint, remote.name) else stringResource(R.string.talk_wait)
        Text(
            lastWords(talk.words).ifEmpty { hint }, Modifier.semantics { if (talk.words.isEmpty()) liveRegion = LiveRegionMode.Polite },
            if (talk.words.isEmpty()) roles.onSurfaceVariant else roles.onSurface, maxLines = lines, overflow = if (talk.words.isEmpty()) TextOverflow.Ellipsis else TextOverflow.StartEllipsis,
            style = MaterialTheme.typography.bodyLarge,
        )
    }
    val language: @Composable () -> Unit = {
        if (tongue != null) {
            val name = tongue.getDisplayLanguage(tongue)
            val says = stringResource(R.string.talk_language, name)
            TextButton(
                {
                    val next = tongues.after(tongue)
                    model.choices.tongue = next.language
                    talk.speaks(next.toLanguageTag())
                },
                Modifier.heightIn(min = 48.dp).semantics { contentDescription = says },
            ) { Text(name) }
        }
    }
    val enterKey: @Composable () -> Unit = { Round(R.drawable.ic_enter, R.string.key_enter, roles.secondaryContainer, roles.onSecondaryContainer, enter) }
    val stop: @Composable () -> Unit = { Round(R.drawable.ic_stop, R.string.talk_stop, roles.primary, roles.onPrimary, talk::stop) }
    // On its side, the phone has room beside the words and none to spare below them.
    val low = LocalConfiguration.current.screenHeightDp < 480
    Surface(
        Modifier.widthIn(max = 600.dp).fillMaxWidth().pointerInput(Unit) { detectTapGestures {} }, MaterialTheme.shapes.extraLarge, roles.surfaceContainerHigh,
    ) {
        if (low) Row(Modifier.padding(20.dp, 4.dp, 8.dp, 4.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) { said(1) }
            Wave({ talk.loud }, Modifier.weight(0.4f), high = 28.dp)
            language()
            enterKey()
            stop()
        } else Column(Modifier.padding(20.dp, 16.dp, 12.dp, 12.dp), Arrangement.spacedBy(12.dp)) {
            Box(Modifier.padding(end = 8.dp)) { said(3) }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Wave({ talk.loud }, Modifier.weight(1f))
                language()
                enterKey()
                stop()
            }
        }
    }
}

@Composable
private fun Round(@DrawableRes symbol: Int, @StringRes text: Int, color: Color, ink: Color, onClick: () -> Unit) {
    val name = stringResource(text)
    FilledIconButton(onClick, Modifier.size(52.dp).semantics { contentDescription = name }, colors = IconButtonDefaults.filledIconButtonColors(color, ink)) {
        Icon(painterResource(symbol), null, Modifier.size(24.dp))
    }
}
