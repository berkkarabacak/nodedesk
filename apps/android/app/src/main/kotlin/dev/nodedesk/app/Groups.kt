package dev.nodedesk.app

import androidx.annotation.DrawableRes
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

// Rows that belong together: one card with round corners outside, and a thin line between two rows.

/** The gap between two rows of a group. */
val GAP = 1.dp

/** The corners of one row: those at its start and those at its end. */
data class Corner(val start: Dp, val end: Dp)

/** [place] counts from 0. */
fun corner(place: Int, count: Int, outer: Dp = 18.dp, inner: Dp = 0.dp) =
    Corner(if (place == 0) outer else inner, if (place == count - 1) outer else inner)

/** For rows below each other. */
fun below(corner: Corner) = RoundedCornerShape(corner.start, corner.start, corner.end, corner.end)

/** For parts beside each other. */
private fun beside(corner: Corner) =
    RoundedCornerShape(topStart = corner.start, bottomStart = corner.start, topEnd = corner.end, bottomEnd = corner.end)

/** Collects the rows, because each has to know its place. */
class Rows {
    internal val all = mutableListOf<Pair<Any?, @Composable (Shape) -> Unit>>()

    /** A row that can move has a [key], so that a screen reader goes with it. */
    fun row(key: Any? = null, content: @Composable (Shape) -> Unit) {
        all += key to content
    }
}

@Composable
fun Group(title: String? = null, rows: Rows.() -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(GAP)) {
    if (title != null) GroupTitle(title)
    val all = Rows().apply(rows).all
    all.forEachIndexed { place, (key, row) -> key(key ?: place) { row(below(corner(place, all.size))) } }
}

@Composable
fun GroupTitle(title: String, modifier: Modifier = Modifier) = Text(
    title, modifier.padding(16.dp, 0.dp, 16.dp, 8.dp).semantics { heading() }, roles.onSurfaceVariant, style = MaterialTheme.typography.titleSmall,
)

/** What every row has: a name, perhaps an explanation, and something in front and at the end. */
@Composable
private fun Body(
    title: String, text: String?, modifier: Modifier = Modifier, color: Color = roles.onSurface,
    front: (@Composable () -> Unit)? = null, end: (@Composable RowScope.() -> Unit)? = null,
) = Row(modifier.heightIn(min = 52.dp).padding(16.dp, 10.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
    front?.invoke()
    Column(Modifier.weight(1f)) {
        Text(title, color = color, style = MaterialTheme.typography.titleMedium)
        if (text != null) Text(text, color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    }
    end?.invoke(this)
}

/** A row that only says something. [live]: a screen reader says it again when it changes. */
fun Rows.said(title: String, text: String? = null, live: Boolean = false, front: (@Composable () -> Unit)? = null) = row { shape ->
    val spoken = if (live) Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite } else Modifier
    Surface(Modifier.fillMaxWidth().then(spoken), shape, roles.surfaceContainer) { Body(title, text, front = front) }
}

/** A row that opens or does something. [bad]: something is gone afterwards. */
fun Rows.link(
    title: String, text: String? = null, @DrawableRes symbol: Int = R.drawable.ic_next, bad: Boolean = false, front: (@Composable () -> Unit)? = null, onClick: () -> Unit,
) = row { shape ->
    val color = if (bad) roles.error else roles.onSurface
    Surface(onClick, Modifier.fillMaxWidth().semantics { role = Role.Button }, shape = shape, color = roles.surfaceContainer) {
        Body(title, text, color = color, front = front) { Symbol(symbol, if (bad) color else roles.onSurfaceVariant, 18.dp) }
    }
}

/** On or off. The whole row can be tapped. */
fun Rows.switch(title: String, text: String? = null, on: Boolean, change: (Boolean) -> Unit) = row { shape ->
    val buzz = rememberBuzz()
    val turn = Modifier.toggleable(on, role = Role.Switch) {
        buzz(Buzz.Tap)
        change(it)
    }
    Surface(Modifier.fillMaxWidth(), shape, roles.surfaceContainer) { Body(title, text, turn) { Switch(on, null) } }
}

/** One of the answers of a [choice]. */
class Choice<T>(val value: T, val name: String, val text: String? = null)

/**
 * One of several. Two or three short answers are beside each other. Answers with an explanation, and all of them if
 * the letters are large, are below each other.
 */
fun <T> Rows.choice(title: String, text: String? = null, all: List<Choice<T>>, chosen: T, choose: (T) -> Unit) = row { shape ->
    val buzz = rememberBuzz()
    val take = { value: T ->
        if (value != chosen) {
            buzz(Buzz.Tap)
            choose(value)
        }
    }
    Surface(Modifier.fillMaxWidth(), shape, roles.surfaceContainer) {
        Column(Modifier.padding(bottom = 12.dp)) {
            Body(title, text)
            if (LocalRoom.current.large || all.size > 3 || all.any { it.text != null }) Column(Modifier.selectableGroup()) {
                for (one in all) Row(
                    Modifier.fillMaxWidth().selectable(one.value == chosen, role = Role.RadioButton) { take(one.value) }
                        .heightIn(min = 48.dp).padding(16.dp, 6.dp),
                    Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
                ) {
                    RadioButton(one.value == chosen, null)
                    Column(Modifier.weight(1f)) {
                        Text(one.name, style = MaterialTheme.typography.bodyLarge)
                        if (one.text != null) Text(one.text, color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    }
                }
            } else Row(
                // All as high as the highest, if a word needs a second line.
                Modifier.padding(horizontal = 16.dp).height(IntrinsicSize.Min).clip(MaterialTheme.shapes.medium).selectableGroup(), Arrangement.spacedBy(GAP),
            ) {
                all.forEachIndexed { place, one ->
                    Half(one.name, one.value == chosen, all.size > 2, corner(place, all.size, 14.dp), Modifier.weight(1f)) { take(one.value) }
                }
            }
        }
    }
}

/** [narrow]: there are three of them, and a word such as "Sideways" must not break. */
@Composable
private fun Half(name: String, on: Boolean, narrow: Boolean, corner: Corner, modifier: Modifier, choose: () -> Unit) {
    val color by animateColorAsState(if (on) roles.primary else roles.surfaceContainerHighest, Motion.fade(), label = "half")
    Box(
        modifier.fillMaxHeight().clip(beside(corner)).background(color).selectable(on, role = Role.RadioButton, onClick = choose)
            .heightIn(min = 48.dp).padding(if (narrow) 4.dp else 8.dp, 8.dp),
        Alignment.Center,
    ) {
        val style = if (narrow) MaterialTheme.typography.labelMedium else MaterialTheme.typography.labelLarge
        Text(name, color = if (on) roles.onPrimary else roles.onSurface, textAlign = TextAlign.Center, style = style)
    }
}

/** How many places a slider has between its ends. */
fun stops(range: ClosedFloatingPointRange<Float>, step: Float) = (((range.endInclusive - range.start) / step).roundToInt() - 1).coerceAtLeast(0)

/** The place next to [value]. Adding up steps would make 0.30000001 out of 0.3. */
fun snap(value: Float, range: ClosedFloatingPointRange<Float>, step: Float): Float {
    val place = ((value - range.start) / step).roundToInt()
    return (((range.start + place * step) * 1000).roundToInt() / 1000f).coerceIn(range)
}

/** A number. Every step counts at once and can be felt. [say] writes the number with its unit. */
fun Rows.slider(
    title: String, text: String? = null, value: Float, range: ClosedFloatingPointRange<Float>, step: Float,
    say: @Composable (Float) -> String, change: (Float) -> Unit,
) = row { shape ->
    val buzz = rememberBuzz()
    // Two events of the finger can come before the page knows the new value.
    var told by remember(value) { mutableFloatStateOf(value) }
    val said = say(value)
    Surface(Modifier.fillMaxWidth(), shape, roles.surfaceContainer) {
        Column {
            // The slider says both itself.
            Body(title, text, Modifier.clearAndSetSemantics {}) { Text(said, color = roles.primary, style = MaterialTheme.typography.titleMedium) }
            Slider(
                value.coerceIn(range),
                {
                    val next = snap(it, range, step)
                    if (next != told) {
                        told = next
                        buzz(Buzz.Tick)
                        change(next)
                    }
                },
                Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp).widthIn(max = 480.dp).semantics {
                    contentDescription = listOfNotNull(title, text).joinToString(". ")
                    stateDescription = said
                },
                valueRange = range, steps = stops(range, step),
            )
        }
    }
}
