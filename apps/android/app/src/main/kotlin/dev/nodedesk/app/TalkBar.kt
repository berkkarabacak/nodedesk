package dev.nodedesk.app

import androidx.annotation.StringRes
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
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

/** How loud something is. [level]: from 0 to 1. It is only asked while it is drawn. */
@Composable
fun Loudness(level: () -> Float, modifier: Modifier = Modifier, color: Color = States.microphone.color, high: Dp = 8.dp) = Box(
    modifier.fillMaxWidth().height(high).clip(CircleShape).background(roles.surfaceContainerHighest).drawBehind {
        val wide = size.width * level().coerceIn(0f, 1f)
        if (wide > 0) drawRoundRect(color, size = Size(wide.coerceAtLeast(size.height), size.height), cornerRadius = CornerRadius(size.height / 2))
    },
) { Spacer(Modifier.fillMaxHeight()) }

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
            if (talk.words.isEmpty()) roles.onSurfaceVariant else roles.onSurface, maxLines = lines, overflow = TextOverflow.StartEllipsis,
            style = MaterialTheme.typography.bodyLarge,
        )
        Loudness({ talk.loud })
    }
    val buttons: @Composable () -> Unit = {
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
        Small(R.string.key_enter, roles.secondaryContainer, roles.onSecondaryContainer, enter)
        Small(R.string.talk_stop, roles.primary, roles.onPrimary, talk::stop)
    }
    // On its side, the phone has room beside the words and none to spare below them.
    val low = LocalConfiguration.current.screenHeightDp < 480
    Surface(
        Modifier.widthIn(max = 600.dp).fillMaxWidth().pointerInput(Unit) { detectTapGestures {} }, MaterialTheme.shapes.large, roles.surfaceContainerHigh,
    ) {
        if (low) Row(Modifier.padding(16.dp, 4.dp, 8.dp, 4.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) { said(1) }
            buttons()
        } else Column(Modifier.padding(16.dp, 12.dp, 12.dp, 8.dp), Arrangement.spacedBy(8.dp)) {
            said(3)
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.End), Alignment.CenterVertically) { buttons() }
        }
    }
}

@Composable
private fun Small(@StringRes text: Int, color: Color, ink: Color, onClick: () -> Unit) =
    Button(onClick, Modifier.heightIn(min = 48.dp), shape = CircleShape, colors = ButtonDefaults.buttonColors(color, ink)) {
        Text(stringResource(text), style = MaterialTheme.typography.labelLarge)
    }
