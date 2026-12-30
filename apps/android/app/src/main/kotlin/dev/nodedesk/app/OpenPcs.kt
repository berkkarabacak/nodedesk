package dev.nodedesk.app

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.roundToInt

// Several PCs can be open. The button with the name of the present one goes to the others: a tap shows all of them as
// cards, and a finger that moves to the side goes to the next one at once.

/** So far a finger has to move to the side, in dp. */
private const val FAR = 40

/** How many cards stand beside each other in this [width] in dp. Larger [letters] need more room. */
fun cardsBeside(width: Float, letters: Float) = (width / (150 * letters.coerceAtLeast(1f))).toInt().coerceIn(1, 4)

/** A small number: so many PCs are open. */
@Composable
fun Count(count: Int, modifier: Modifier = Modifier) = Box(modifier.background(roles.primary, CircleShape).padding(horizontal = 6.dp), Alignment.Center) {
    Text("$count", Modifier.clearAndSetSemantics {}, roles.onPrimary, style = MaterialTheme.typography.labelSmall)
}

/** The name of the PC in front. It stands above the bar if there is room. */
@Composable
fun NameButton(hands: Hands) {
    val count = hands.model.pcs.size
    val feel = rememberBuzz()
    val name = hands.remote.name
    val says = if (count > 1) stringResource(R.string.open_pcs_count, name, "$count") else stringResource(R.string.open_pcs_one, name)
    val next = stringResource(R.string.act_next_pc)
    var way by remember { mutableFloatStateOf(0f) }
    val several by rememberUpdatedState(count > 1)
    val swipe = Modifier.pointerInput(Unit) {
        detectHorizontalDragGestures(
            onDragStart = { way = 0f },
            onDragEnd = {
                // As with pages: what comes next is on the right.
                if (several && abs(way) >= FAR.dp.toPx()) {
                    feel(Buzz.Tap)
                    hands.next(if (way < 0) 1 else -1)
                }
                way = 0f
            },
            onDragCancel = { way = 0f },
        ) { change, by ->
            change.consume()
            if (several) way += by
        }
    }
    Row(
        Modifier.offset { IntOffset((way / 3).roundToInt(), 0) }.widthIn(max = 320.dp).heightIn(min = 48.dp).clip(CircleShape).background(roles.surfaceContainerHigh)
            .then(swipe).clickable(role = Role.Button) { feel(Buzz.Tap); hands.pcs() }
            .semantics(mergeDescendants = true) {
                contentDescription = says
                if (count > 1) customActions = listOf(CustomAccessibilityAction(next) { hands.next(1); true })
            }.padding(18.dp, 8.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        Symbol(R.drawable.ic_pc, size = 20.dp)
        Text(name, Modifier.weight(1f, false).clearAndSetSemantics {}, roles.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelLarge)
        if (count > 1) Count(count)
    }
}

/** All PCs that are open. [here] is the one behind the cards. */
@Composable
fun ColumnScope.OpenPcs(model: Model, here: Remote, close: () -> Unit) {
    val scroll = rememberScrollState()
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(R.string.open_pcs), Modifier.weight(1f).semantics { heading() }, roles.onSurface, style = MaterialTheme.typography.headlineSmall)
        SymbolButton(R.drawable.ic_close, stringResource(R.string.close), close)
    }
    BoxWithConstraints(Modifier.weight(1f, false).fadeBelow(scroll, roles.surfaceContainer).verticalScroll(scroll).padding(vertical = 8.dp)) {
        val beside = cardsBeside(maxWidth.value, LocalDensity.current.fontScale)
        val cards = model.pcs + null
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            for (row in cards.chunked(beside)) Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), Arrangement.spacedBy(12.dp)) {
                for (one in row) {
                    if (one == null) Another(Modifier.weight(1f).fillMaxHeight(), model::home)
                    else Card(one, one === here, Modifier.weight(1f).fillMaxHeight(), { if (one === here) close() else model.choose(one.id) }) { model.close(one) }
                }
                if (row.size < beside) Spacer(Modifier.weight((beside - row.size).toFloat()))
            }
        }
    }
}

/** Shows what was last seen on the PC. The whole card goes there, only the cross ends the connection. */
@Composable
private fun Card(one: Remote, here: Boolean, modifier: Modifier, go: () -> Unit, close: () -> Unit) {
    val state = stringResource(
        when {
            here -> R.string.open_here
            one.asleep -> R.string.open_asleep
            one.link == LinkState.Connected -> R.string.open_connected
            one.link == LinkState.Ended -> R.string.open_gone
            else -> R.string.open_connecting
        },
    )
    val shape = MaterialTheme.shapes.large
    val edge = if (here) Modifier.border(2.dp, roles.primary, shape) else Modifier
    val label = stringResource(if (here) R.string.open_stay else R.string.open_go, one.name)
    Column(modifier.clip(shape).background(roles.surfaceContainerHighest).then(edge).clickable(onClickLabel = label, role = Role.Button, onClick = go)) {
        Box(Modifier.fillMaxWidth().aspectRatio(16f / 10).background(roles.surfaceContainerLow), Alignment.Center) {
            val small = one.small
            if (small == null) Symbol(R.drawable.ic_pc, roles.onSurfaceVariant, 32.dp)
            else Image(small.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        }
        Row(Modifier.padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                Text(one.name, color = roles.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleSmall)
                Text(state, color = if (here || one.there) roles.primary else roles.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelMedium)
            }
            SymbolButton(R.drawable.ic_close, stringResource(R.string.open_close, one.name), close)
        }
    }
}

@Composable
private fun Another(modifier: Modifier, open: () -> Unit) = Column(
    modifier.clip(MaterialTheme.shapes.large).border(1.dp, roles.outlineVariant, MaterialTheme.shapes.large).clickable(role = Role.Button, onClick = open)
        .heightIn(min = 120.dp).padding(12.dp),
    Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally,
) {
    Symbol(R.drawable.ic_add, roles.primary, 28.dp)
    Text(stringResource(R.string.open_another), color = roles.primary, style = MaterialTheme.typography.labelLarge)
}
