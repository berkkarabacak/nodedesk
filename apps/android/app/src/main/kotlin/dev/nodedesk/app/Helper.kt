package dev.nodedesk.app

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** Nobody writes that much. In UTF-8 it is less than the PC takes. */
private const val MAX_DRAFT = 4000

/** Next to the picture: what the person wants from the AI on the PC, and what it does. [low]: there is little room. */
@Composable
fun HelperPanel(model: Model, remote: Remote, low: Boolean, listen: () -> Unit, done: () -> Unit, modifier: Modifier) {
    val state = remote.helper ?: return
    fun send() {
        if (remote.draft.isBlank()) return
        model.tell(remote.draft)
        remote.draft = ""
        done()
    }
    Surface(modifier.pointerInput(Unit) { detectTapGestures {} }, MaterialTheme.shapes.extraLarge, roles.surfaceContainer) {
        Column {
            if (!low) Row(Modifier.padding(start = 20.dp, top = 4.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.helper), Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleMedium)
                SymbolButton(R.drawable.ic_close, stringResource(R.string.close)) {
                    remote.helperOpen = false
                    done()
                }
            }
            Said(remote, state, Modifier.weight(1f))
            if (state != HelperState.Off) Column(Modifier.padding(12.dp), Arrangement.spacedBy(8.dp)) {
                if (state == HelperState.Working || state == HelperState.Paused) Doing(model, remote, state)
                if (remote.asked) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (answer in listOf(R.string.yes, R.string.no)) {
                        val text = stringResource(answer)
                        SmallButton(answer, roles.secondaryContainer, roles.onSecondaryContainer) { model.tell(text) }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) {
                    val label = stringResource(R.string.helper_field)
                    OutlinedTextField(
                        remote.draft, { remote.draft = it.take(MAX_DRAFT) }, Modifier.weight(1f).semantics { contentDescription = label },
                        textStyle = MaterialTheme.typography.bodyLarge,
                        placeholder = { Text(stringResource(R.string.helper_example), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge) },
                        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Send),
                        keyboardActions = KeyboardActions { send() }, maxLines = if (low) 2 else 5, shape = MaterialTheme.shapes.large,
                    )
                    val speak = remote.draft.isBlank()
                    FilledIconButton({ if (speak) listen() else send() }, Modifier.size(56.dp), shape = CircleShape) {
                        if (speak) Symbol(R.drawable.ic_speak, roles.onPrimary, label = stringResource(R.string.speak))
                        else Symbol(R.drawable.ic_send, roles.onPrimary, label = stringResource(R.string.send))
                    }
                }
            }
        }
    }
}

/** The conversation. It stays at the end unless the person scrolls back. */
@Composable
private fun Said(remote: Remote, state: HelperState, modifier: Modifier) = SelectionContainer(modifier) {
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState(), reverseScrolling = true).padding(20.dp, 8.dp),
        Arrangement.spacedBy(12.dp),
    ) {
        for ((_, who, text) in remote.said) when (who) {
            Who.Person -> Box(Modifier.fillMaxWidth().padding(start = 32.dp), Alignment.CenterEnd) {
                Text(text, Modifier.background(roles.surfaceContainerHigh, MaterialTheme.shapes.medium).padding(14.dp, 10.dp), style = MaterialTheme.typography.bodyLarge)
            }
            Who.Helper -> Text(text, style = MaterialTheme.typography.bodyLarge)
            Who.Step -> Text(text, color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            Who.Problem -> Text(text, color = States.warning.color, style = MaterialTheme.typography.bodyLarge)
        }
        if (state == HelperState.Off || remote.said.isEmpty()) {
            val about = if (state == HelperState.Off) state else HelperState.Ready
            Text(words(about, remote.name).text(), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
        }
    }
}

@Composable
private fun Doing(model: Model, remote: Remote, state: HelperState) =
    Row(Modifier.padding(start = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        if (state == HelperState.Working) Wheel(20.dp, 2.dp)
        Text(
            words(state, remote.name).text(), Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite },
            roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
        )
        if (state == HelperState.Paused) SmallButton(R.string.helper_go_on, roles.primary, roles.onPrimary, model::helperGoesOn)
        SmallButton(R.string.helper_stop, roles.error, roles.onError, model::stopHelper)
    }

/** Whoever has closed the rest must still see what the helper does, and be able to stop it. */
@Composable
fun HelperBar(model: Model, remote: Remote, modifier: Modifier) {
    val state = remote.helper ?: return
    val step = remote.said.lastOrNull()?.takeIf { state == HelperState.Working && it.who == Who.Step }
    Surface(modifier.widthIn(max = 600.dp).fillMaxWidth().pointerInput(Unit) { detectTapGestures {} }, MaterialTheme.shapes.large, roles.surfaceContainerHigh) {
        Row(Modifier.padding(end = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Row(
                Modifier.weight(1f).clickable(role = Role.Button) { remote.helperOpen = true }.heightIn(min = 64.dp).padding(16.dp, 8.dp, 8.dp, 8.dp),
                Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
            ) {
                Symbol(R.drawable.ic_helper, roles.primary, 20.dp, stringResource(R.string.helper))
                Text(
                    step?.text ?: words(state, remote.name).text(), Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium,
                )
            }
            if (state == HelperState.Paused) SmallButton(R.string.helper_go_on, roles.primary, roles.onPrimary, model::helperGoesOn)
            SmallButton(R.string.helper_stop, roles.error, roles.onError, model::stopHelper)
        }
    }
}

@Composable
private fun SmallButton(@StringRes text: Int, color: Color, ink: Color, onClick: () -> Unit) =
    Button(onClick, Modifier.heightIn(min = 48.dp), shape = CircleShape, colors = ButtonDefaults.buttonColors(color, ink)) {
        Text(stringResource(text), style = MaterialTheme.typography.labelLarge)
    }
