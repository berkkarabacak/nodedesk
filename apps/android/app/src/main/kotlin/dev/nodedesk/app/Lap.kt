package dev.nodedesk.app

import android.icu.util.ULocale
import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.Dp
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import java.util.Locale

// A foldable phone that is half open stands on the table like a small laptop: the picture of the PC is above the fold,
// keys and a touchpad are below it.

/** So much has to be above the fold and below it, in dp. Otherwise the page stays as it is. */
private const val ABOVE = 200
private const val BELOW = 240

/** What the keys leave for the touchpad, in dp. */
private const val PAD = 112

/** What lies on the table, in pixels from the lower edge of the window. The first [gap] of it belongs to the fold. */
data class Lap(val high: Int, val gap: Int) {
    val on get() = high > 0
}

val FLAT = Lap(0, 0)

/** The fold goes from [top] to [bottom] of a window that is so [high]. All of it is in pixels, and [dp] has so many. */
fun lap(top: Int, bottom: Int, high: Int, dp: Float) = if (top >= ABOVE * dp && high - bottom >= BELOW * dp) Lap(high - top, bottom - top) else FLAT

/** How high a row of keys is in a lap of this [height], in dp. */
fun lapRow(height: Float) = ((height - PAD - UNDER) / (LETTER_ROWS + 1)).coerceIn(28f, 46f)

/** Whether NodeDesk's own keys can write this language. The others need the keyboard of the phone. */
fun Locale.latin() = ULocale.addLikelySubtags(ULocale.forLocale(this)).script == "Latn"

/** What is below the fold belongs to the keys and the touchpad, so a card stays above it. */
val LocalLap = compositionLocalOf { FLAT }

@Composable
fun currentLap(): Lap {
    val activity = LocalActivity.current ?: return FLAT
    val layout by remember(activity) { WindowInfoTracker.getOrCreate(activity).windowLayoutInfo(activity) }.collectAsState(null)
    val high = LocalWindowInfo.current.containerSize.height
    val fold = layout?.displayFeatures?.filterIsInstance<FoldingFeature>()
        ?.find { it.state == FoldingFeature.State.HALF_OPENED && it.orientation == FoldingFeature.Orientation.HORIZONTAL } ?: return FLAT
    return lap(fold.bounds.top, fold.bounds.bottom, high, LocalDensity.current.density)
}

@Composable
fun Int.asDp(): Dp = with(LocalDensity.current) { toDp() }
