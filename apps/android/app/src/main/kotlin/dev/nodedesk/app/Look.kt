package dev.nodedesk.app

import android.animation.ValueAnimator
import android.os.Build
import android.view.HapticFeedbackConstants
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.HapticFeedbackConstantsCompat
import androidx.core.view.ViewCompat
import kotlinx.coroutines.delay

// The look from docs/one-app.md. Every page takes its colours from the roles, so that the wallpaper can change them.
val Palette = darkColorScheme(
    primary = Color(0xFF6EE7B7), onPrimary = Color(0xFF022C22),
    primaryContainer = Color(0xFF0F3D31), onPrimaryContainer = Color(0xFFA7F3D0), inversePrimary = Color(0xFF0B6B50),
    secondary = Color(0xFFC9C9D1), onSecondary = Color(0xFF09090B),
    secondaryContainer = Color(0xFF323238), onSecondaryContainer = Color(0xFFFAFAFA),
    tertiary = Color(0xFFA7F3D0), onTertiary = Color(0xFF022C22),
    tertiaryContainer = Color(0xFF0F3D31), onTertiaryContainer = Color(0xFFA7F3D0),
    background = Color(0xFF09090B), onBackground = Color(0xFFFAFAFA),
    surface = Color(0xFF09090B), onSurface = Color(0xFFFAFAFA), onSurfaceVariant = Color(0xFFA1A1AA),
    surfaceVariant = Color(0xFF27272C), surfaceTint = Color(0xFF6EE7B7),
    surfaceDim = Color(0xFF09090B), surfaceBright = Color(0xFF323238),
    surfaceContainerLowest = Color(0xFF050506), surfaceContainerLow = Color(0xFF121215), surfaceContainer = Color(0xFF1C1C20),
    surfaceContainerHigh = Color(0xFF27272C), surfaceContainerHighest = Color(0xFF323238),
    inverseSurface = Color(0xFFFAFAFA), inverseOnSurface = Color(0xFF09090B),
    outline = Color(0xFF71717A), outlineVariant = Color(0xFF27272A), // For lines, never for text.
    error = Color(0xFFFCA5A5), onError = Color(0xFF09090B), errorContainer = Color(0xFF4A1B1B), onErrorContainer = Color(0xFFFCA5A5),
)

/** The same for light pages. Cards are white, and what stands on a card is a little darker. */
val Daylight = lightColorScheme(
    primary = Color(0xFF0B6B50), onPrimary = Color.White,
    primaryContainer = Color(0xFFCFF5E5), onPrimaryContainer = Color(0xFF064E3B), inversePrimary = Color(0xFF6EE7B7),
    secondary = Color(0xFF52525B), onSecondary = Color.White,
    secondaryContainer = Color(0xFFE4E4E7), onSecondaryContainer = Color(0xFF18181B),
    tertiary = Color(0xFF065F46), onTertiary = Color.White,
    tertiaryContainer = Color(0xFFCFF5E5), onTertiaryContainer = Color(0xFF064E3B),
    background = Color(0xFFF4F4F5), onBackground = Color(0xFF18181B),
    surface = Color(0xFFF4F4F5), onSurface = Color(0xFF18181B), onSurfaceVariant = Color(0xFF52525B),
    surfaceVariant = Color(0xFFE4E4E7), surfaceTint = Color(0xFF0B6B50),
    surfaceDim = Color(0xFFE4E4E7), surfaceBright = Color.White,
    surfaceContainerLowest = Color.White, surfaceContainerLow = Color(0xFFFAFAFA), surfaceContainer = Color.White,
    surfaceContainerHigh = Color(0xFFEDEDF0), surfaceContainerHighest = Color(0xFFE4E4E7),
    inverseSurface = Color(0xFF18181B), inverseOnSurface = Color(0xFFFAFAFA),
    outline = Color(0xFF71717A), outlineVariant = Color(0xFFDCDCE0),
    error = Color(0xFFB91C1C), onError = Color.White, errorContainer = Color(0xFFFDE4E4), onErrorContainer = Color(0xFF991B1B),
)

/** A colour that says something. [color] can be read on every page and on its [container], and [on] on the colour itself. */
class Meaning(val color: Color, val on: Color, val container: Color)

/** What these say must look the same on every phone, so the wallpaper never changes them. */
class Meanings(val online: Meaning, val warning: Meaning, val microphone: Meaning = online)

val DarkMeanings = Meanings(
    Meaning(Color(0xFF6EE7B7), Color(0xFF022C22), Color(0xFF0F3D31)), Meaning(Color(0xFFFCD34D), Color(0xFF231B02), Color(0xFF3A2E05)),
)
val LightMeanings = Meanings(Meaning(Color(0xFF0B6B50), Color.White, Color(0xFFCFF5E5)), Meaning(Color(0xFF854D0E), Color.White, Color(0xFFFEF3C7)))

private val LocalMeanings = staticCompositionLocalOf { DarkMeanings }
val States: Meanings @Composable @ReadOnlyComposable get() = LocalMeanings.current

/**
 * The see-through keyboard. [ink] and [edge] are as far apart as two colours can be: whatever the PC shows behind a letter,
 * either the letter or the edge around it stands out from that. The person only chooses how much the rest lets [through],
 * from 0 to 1.
 */
object Clear {
    val ink = Color.White
    val edge = Color.Black

    /** What all keys lie on, and one key. Both stay faint. */
    fun back(through: Float) = Color.Black.copy(alpha = 0.95f - 0.87f * through)
    fun key(through: Float) = Color.White.copy(alpha = 0.16f - 0.1f * through)
    val line = Color.White.copy(alpha = 0.24f)
    val pressed = Color.White.copy(alpha = 0.4f)

    /** The letter above a finger. Nothing has to be seen through that. */
    val bubble = Color(0xFF323238)

    /** For trying it in the settings: something light, something colourful and something dark. */
    val sample = listOf(0xFFFFFFFF, 0xFFFDE047, 0xFFF97316, 0xFFDB2777, 0xFF2563EB, 0xFF09090B).map(::Color)
}

val roles: ColorScheme @Composable @ReadOnlyComposable get() = MaterialTheme.colorScheme

/** Lines of about the same length look better than a last line with one word. */
private fun letters(
    size: Int, line: Int, weight: FontWeight = FontWeight.Normal, breaks: LineBreak = LineBreak.Heading, space: TextUnit = TextUnit.Unspecified,
) = TextStyle(fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, letterSpacing = space, lineBreak = breaks)

private val texts = Typography(
    displaySmall = letters(26, 32, FontWeight.SemiBold, space = (-0.3).sp), // The first page.
    headlineSmall = letters(20, 26, FontWeight.SemiBold), // The title of a card.
    titleLarge = letters(18, 24, FontWeight.SemiBold), // The title of a page.
    titleMedium = letters(16, 22, FontWeight.Medium),
    titleSmall = letters(13, 18, FontWeight.SemiBold),
    bodyLarge = letters(15, 22, breaks = LineBreak.Paragraph),
    bodyMedium = letters(13, 18, breaks = LineBreak.Paragraph),
    labelLarge = letters(15, 20, FontWeight.Medium),
    labelMedium = letters(13, 17, FontWeight.Medium),
    labelSmall = letters(12, 16, FontWeight.Medium),
)

private val shapes = Shapes(
    extraSmall = RoundedCornerShape(6.dp), small = RoundedCornerShape(10.dp), medium = RoundedCornerShape(14.dp),
    large = RoundedCornerShape(18.dp), extraLarge = RoundedCornerShape(24.dp),
)

/** How things move. Springs can be interrupted, so nobody waits for them. */
object Motion {
    /** Panels, cards and everything that finds another place. */
    fun <T> move(): FiniteAnimationSpec<T> = spring(0.8f, 380f)

    /** What a finger presses. */
    fun <T> quick(): FiniteAnimationSpec<T> = spring(0.6f, 800f)

    /** Colours and what appears or disappears. It never swings. */
    fun <T> fade(): FiniteAnimationSpec<T> = spring(1f, 1600f)
}

/** What the fingers feel. */
enum class Buzz(val kind: Int) {
    /** Something was turned on or off, or chosen. */
    Tap(HapticFeedbackConstants.VIRTUAL_KEY),

    /** A key of the row above the phone's keyboard. */
    Key(HapticFeedbackConstants.KEYBOARD_TAP),

    /** Something was held long enough. */
    Hold(HapticFeedbackConstants.LONG_PRESS),

    /** One step of a slider. */
    Tick(HapticFeedbackConstantsCompat.SEGMENT_TICK),
    Confirm(HapticFeedbackConstantsCompat.CONFIRM),
    Reject(HapticFeedbackConstantsCompat.REJECT),
}

private val LocalVibration = staticCompositionLocalOf { true }

/** Makes the phone buzz, unless the person has turned that off. */
@Composable
fun rememberBuzz(): (Buzz) -> Unit {
    val view = LocalView.current
    val on = LocalVibration.current
    return remember(view, on) { { if (on) ViewCompat.performHapticFeedback(view, it.kind) } }
}

/** Older versions of Android cannot tell the colours of the wallpaper. */
val knowsWallpaper = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

/** Whether the pages are light now. */
@Composable
fun Shade.light() = this == Shade.Light || this == Shade.Phone && !isSystemInDarkTheme()

/** [wallpaper]: the colours of the person's wallpaper in place of our own. */
@Composable
fun Look(wallpaper: Boolean = false, vibration: Boolean = true, light: Boolean = false, content: @Composable () -> Unit) {
    val colors = when {
        wallpaper && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> LocalContext.current.let { if (light) dynamicLightColorScheme(it) else dynamicDarkColorScheme(it) }
        light -> Daylight
        else -> Palette
    }
    CompositionLocalProvider(LocalVibration provides vibration, LocalMeanings provides if (light) LightMeanings else DarkMeanings) {
        MaterialTheme(colors, shapes, texts, content)
    }
}

@Composable
fun Symbol(@DrawableRes id: Int, tint: Color = roles.onSurface, size: Dp = 24.dp, label: String? = null) =
    Icon(painterResource(id), label, Modifier.size(size), tint)

/** A symbol without a text, so `label` says what it does. */
@Composable
fun SymbolButton(@DrawableRes id: Int, label: String, onClick: () -> Unit) =
    IconButton(onClick, Modifier.size(48.dp)) { Symbol(id, label = label) }

/** The symbol in front of a row or above a text. */
@Composable
fun Tile(@DrawableRes id: Int, modifier: Modifier = Modifier, tint: Color = roles.primary, size: Dp = 48.dp, color: Color = roles.surfaceContainerHigh) =
    Box(modifier.size(size).background(color, RoundedCornerShape(size / 3)), Alignment.Center) { Symbol(id, tint, size / 2) }

/** A pill that gets corners while a finger is on it. [quiet]: it is not what most people want here. */
@Composable
fun MainButton(@StringRes text: Int, modifier: Modifier = Modifier, quiet: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val touches = remember { MutableInteractionSource() }
    val pressed by touches.collectIsPressedAsState()
    val corner by animateDpAsState(if (pressed) 14.dp else 24.dp, Motion.quick(), label = "corner")
    val colors = if (quiet) ButtonDefaults.buttonColors(roles.secondaryContainer, roles.onSecondaryContainer) else ButtonDefaults.buttonColors()
    // The spring swings a bit beyond both ends.
    Button(
        onClick, modifier.heightIn(min = 48.dp), enabled, RoundedCornerShape(corner.coerceAtLeast(0.dp)), colors, interactionSource = touches,
    ) {
        Text(stringResource(text), textAlign = TextAlign.Center, style = MaterialTheme.typography.labelLarge)
    }
}

/**
 * How well something can be seen that breathes while [on]. It ends by itself after nine seconds, because it keeps the
 * phone awake, and stands still if the person has turned off the animations of Android.
 */
@Composable
fun rememberBreath(on: Boolean): () -> Float {
    val strength = remember { Animatable(1f) }
    LaunchedEffect(on) {
        if (on && ValueAnimator.areAnimatorsEnabled()) repeat(5) {
            strength.animateTo(0.35f, tween(900))
            strength.animateTo(1f, tween(900))
        }
        strength.animateTo(1f, Motion.fade())
    }
    return remember { { strength.value } }
}

/**
 * Something takes a while. It stops turning after ten seconds, because it keeps the phone awake, and never turns if
 * the person has turned off the animations of Android.
 */
@Composable
fun Wheel(size: Dp, stroke: Dp = 3.dp) {
    var turns by remember { mutableStateOf(ValueAnimator.areAnimatorsEnabled()) }
    LaunchedEffect(Unit) {
        delay(10_000)
        turns = false
    }
    if (turns) CircularProgressIndicator(Modifier.size(size), strokeWidth = stroke)
    else CircularProgressIndicator({ 0.7f }, Modifier.size(size), strokeWidth = stroke)
}

/** Asks before something happens. While it is `busy`, the answer of the person is on its way. */
@Composable
fun Question(
    title: String, @StringRes yes: Int, close: () -> Unit, act: () -> Unit, bad: Boolean = false, busy: Boolean = false,
    @StringRes no: Int = R.string.cancel, content: @Composable () -> Unit,
) {
    // The second tap of two must not answer what nobody has read yet.
    var new by remember { mutableStateOf(true) }
    LaunchedEffect(Unit) {
        delay(400)
        new = false
    }
    val colors = if (bad) ButtonDefaults.buttonColors(roles.errorContainer, roles.onErrorContainer) else ButtonDefaults.buttonColors()
    AlertDialog(
        { if (!busy && !new) close() },
        {
            Button({ if (!new) act() }, Modifier.heightIn(min = 48.dp), enabled = !busy, colors = colors) {
                if (busy) Wheel(20.dp, 2.dp) else Text(stringResource(yes))
            }
        },
        dismissButton = { TextButton({ if (!new) close() }, Modifier.heightIn(min = 48.dp)) { Text(stringResource(no)) } },
        title = { Text(title, style = MaterialTheme.typography.headlineSmall) },
        text = { Column(Modifier.verticalScroll(rememberScrollState())) { content() } },
    )
}

/** Stands at the end of the title of every page while the PC hears the microphone, see [SettingsPage]. */
val LocalSign = staticCompositionLocalOf<@Composable () -> Unit> { {} }

/** Shows that there is more below. */
fun Modifier.fadeBelow(scroll: ScrollState, color: Color) = drawWithContent {
    drawContent()
    val high = 40.dp.toPx()
    if (scroll.canScrollForward) drawRect(Brush.verticalGradient(listOf(Color.Transparent, color), size.height - high, size.height), Offset(0f, size.height - high))
}

/**
 * One page with its title. It stays narrow enough to read on wide screens. The
 * content goes on behind the bar at the bottom, so it ends `bottom` above the edge.
 * The title is small, so that the page itself has the room. [front] stands before it.
 */
@Composable
fun Sheet(
    title: String, back: (() -> Unit)? = null, corner: @Composable RowScope.() -> Unit = {}, width: Dp = 600.dp, front: @Composable () -> Unit = {},
    content: @Composable ColumnScope.(bottom: Dp) -> Unit,
) {
    // The keyboard is mostly for the dialogs, so the page behind them does not move. A page with a field makes room itself.
    val edges = WindowInsets.systemBars.union(WindowInsets.displayCutout)
    val room = LocalRoom.current
    val sign = LocalSign.current
    Box(Modifier.fillMaxSize().windowInsetsPadding(edges.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)), Alignment.TopCenter) {
        Column(Modifier.widthIn(max = width).fillMaxSize()) {
            // The title begins where the cards below it begin.
            Row(
                Modifier.padding(horizontal = room.edge - 12.dp).fillMaxWidth().heightIn(min = 56.dp).padding(start = if (back == null) 16.dp else 0.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (back != null) SymbolButton(R.drawable.ic_back, stringResource(R.string.back), back)
                front()
                Text(title, Modifier.weight(1f).padding(start = 4.dp).semantics { heading() }, roles.onSurface, style = MaterialTheme.typography.titleLarge)
                corner()
                sign()
            }
            content(edges.asPaddingValues().calculateBottomPadding())
        }
    }
}
