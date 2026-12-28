package dev.nodedesk.app

import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** An upright phone, a small tablet or a phone that lies, and everything that is wider. */
enum class Width { Compact, Medium, Expanded }

/** How much room the window of the app has. Every page decides with this how it looks, and asks nothing else. */
data class Room(
    val width: Width,
    /** A phone that lies, or half of a screen: things go beside each other, and there is no large title. */
    val low: Boolean,
    /** The person has chosen large letters: things that share a line go below each other. */
    val large: Boolean,
    /** Even larger ones: what is only there to look nice makes room. */
    val huge: Boolean,
) {
    /** Between the content and the edge of the window. */
    val edge: Dp get() = when (width) {
        Width.Compact -> 16.dp
        Width.Medium -> 24.dp
        Width.Expanded -> 32.dp
    }
}

/** The limits are those of Android, so that NodeDesk changes where other apps do. */
fun room(width: Dp, height: Dp, letters: Float) = Room(
    if (width < 600.dp) Width.Compact else if (width < 840.dp) Width.Medium else Width.Expanded,
    height < 480.dp, letters >= 1.3f, letters >= 1.5f,
)

/**
 * Whether the picture can be turned for an app. The [smallest] side of the screen has so many dp. Tablets do not do it:
 * new ones ignore the wish, and others show a small picture between black bars.
 */
fun turns(smallest: Int) = smallest < 600

val LocalRoom = compositionLocalOf { room(360.dp, 740.dp, 1f) }

/** It follows the window through turning, a split screen and other letters. */
@Composable
fun currentRoom(): Room {
    val window = LocalWindowInfo.current.containerDpSize
    return room(window.width, window.height, LocalDensity.current.fontScale)
}
