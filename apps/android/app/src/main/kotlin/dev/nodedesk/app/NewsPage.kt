package dev.nodedesk.app

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

// Newer versions of this app: the card about one, and the page in the settings.

/** The card on the first pages. */
@Composable
fun NewsCard(updates: Updates, modifier: Modifier = Modifier) {
    val tale = if (updates.fresh) updated(updates.copy?.version.orEmpty()) else words(updates.state, updates.offer, updates.loaded, updates.costs)
    if (tale != null) Card(updates, tale, tale.steps, modifier, main = false)
}

/** [main]: it is what the page is about. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Card(updates: Updates, tale: Tale, steps: List<Step>, modifier: Modifier, main: Boolean) {
    val context = LocalContext.current
    val website = stringResource(R.string.website)
    val room = LocalRoom.current
    // The second tap of two must not hit the button that the first one has put there.
    var still by remember(steps) { mutableStateOf(false) }
    LaunchedEffect(steps) {
        delay(400)
        still = true
    }
    val act = { step: Step ->
        if (still) when (step) {
            Step.Update, Step.Allow, Step.Install, Step.Again -> updates.update()
            Step.Website -> visit(context, website)
            Step.Cancel -> updates.cancel()
            Step.Later, Step.Dismiss -> updates.later()
        }
    }
    val title = tale.title.text()
    val spoken = if (tale.restless) Modifier.clearAndSetSemantics { contentDescription = title; liveRegion = LiveRegionMode.Polite }
    else Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }
    Surface(modifier.fillMaxWidth(), MaterialTheme.shapes.extraLarge, roles.surfaceContainer) {
        Column(Modifier.padding(20.dp, 20.dp, 20.dp, 16.dp)) {
            Row(Modifier.fillMaxWidth().then(spoken), Arrangement.spacedBy(16.dp)) {
                if (!room.huge) Box(Modifier.size(44.dp), Alignment.Center) {
                    val symbol = if (tale.bad) R.drawable.ic_problem else if (updates.fresh && !main) R.drawable.ic_check else R.drawable.ic_new
                    if (tale.works) Wheel(28.dp) else Tile(symbol, tint = if (tale.bad) roles.error else roles.primary, size = 44.dp)
                }
                Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) {
                    Text(title, color = roles.onSurface, style = MaterialTheme.typography.titleMedium)
                    for (line in tale.text) Text(line.text(), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
            }
            if (tale.part != null) LinearProgressIndicator(
                { tale.part }, Modifier.padding(top = 16.dp).fillMaxWidth(), roles.primary, roles.surfaceContainerHighest,
            )
            if (steps.isNotEmpty()) FlowRow(Modifier.padding(top = 12.dp), Arrangement.spacedBy(8.dp)) {
                for (step in steps) {
                    val wide = if (room.large) Modifier.fillMaxWidth() else Modifier
                    if (step == steps[0] && step < Step.Cancel) MainButton(step.text, wide, quiet = !main) { act(step) }
                    else TextButton({ act(step) }, wide.heightIn(min = 56.dp)) { Text(stringResource(step.text)) }
                }
            }
        }
    }
}

/** What there is about newer versions, and whether NodeDesk looks for them. */
@Composable
fun NewsPage(updates: Updates, looks: Boolean, back: () -> Unit) {
    val copy = updates.copy ?: return
    val text = texts()
    val tale = words(updates.state, updates.offer, updates.loaded, updates.costs).takeIf { !updates.busy }
    val waits = updates.busy && updates.state == Update.Waits(Until.Pc)
    val line = if (updates.busy) Words(if (waits) R.string.news_waits_pc else R.string.news_busy)
    // The card says that there is one. Then only the look itself is left to say.
    else words(updates.state, updates.offer.takeIf { tale == null }, updates.looking, updates.fault, looks).takeIf { tale == null || updates.looking || updates.fault != null }
    val said = line?.text()
    Sheet(stringResource(R.string.news), back) { bottom ->
        Rolling(bottom) {
            // Here everything stays, so nothing can be put away.
            if (tale != null) Card(updates, tale, tale.steps - setOf(Step.Later, Step.Dismiss), Modifier, main = true)
            Group {
                if (said != null) said(said, live = true)
                if (!updates.busy) link(text(R.string.news_look), symbol = R.drawable.ic_again, onClick = updates::look)
                switch(text(R.string.news_looks), text(R.string.news_looks_text), looks, updates::looks)
            }
            Hint(R.string.news_done_text, copy.version)
        }
    }
}

/** What Android wants to know first. It is the same wherever the person has touched Update. */
@Composable
fun NewsQuestion(updates: Updates) {
    if (updates.explains) Question(
        stringResource(R.string.news_allow_title), R.string.news_allow, { updates.toldWhy(false) }, { updates.toldWhy(true) }, no = R.string.microphone_no,
    ) { Text(stringResource(R.string.news_allow_text), style = MaterialTheme.typography.bodyLarge) }
}
