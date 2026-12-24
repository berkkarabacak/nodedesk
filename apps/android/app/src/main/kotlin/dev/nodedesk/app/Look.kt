package dev.nodedesk.app

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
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
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

// The look from docs/one-app.md, the same on phone and PC.
val Background = Color(0xFF09090B)
val Card = Color(0xFF18181B)
val Line = Color(0xFF27272A)
val Ink = Color(0xFFFAFAFA)
val Quiet = Color(0xFFA1A1AA)
val Accent = Color(0xFF6EE7B7)
val OnAccent = Color(0xFF022C22)
val Warning = Color(0xFFFCD34D)
val Bad = Color(0xFFFCA5A5)
val Corners = RoundedCornerShape(16.dp)
val Edge = BorderStroke(1.dp, Line)

private val colors = darkColorScheme(
    primary = Accent, onPrimary = OnAccent, background = Background, onBackground = Ink,
    surface = Background, onSurface = Ink, onSurfaceVariant = Quiet, outline = Quiet, outlineVariant = Line,
    surfaceContainer = Card, surfaceContainerHigh = Card, surfaceContainerHighest = Line,
    error = Bad, onError = Background,
)

/** Lines of about the same length look better than a last line with one word. */
private fun letters(size: Int, line: Int, weight: FontWeight = FontWeight.Normal) =
    TextStyle(fontSize = size.sp, lineHeight = line.sp, fontWeight = weight, lineBreak = LineBreak.Heading)

private val texts = Typography(
    headlineMedium = letters(28, 34, FontWeight.SemiBold),
    headlineSmall = letters(22, 28, FontWeight.SemiBold),
    titleMedium = letters(17, 23, FontWeight.Medium),
    bodyLarge = letters(16, 24),
    bodyMedium = letters(14, 20),
    labelLarge = letters(16, 20, FontWeight.Medium),
    labelMedium = letters(13, 17, FontWeight.Medium),
)

private val shapes = Shapes(Corners, Corners, Corners, Corners, Corners)

@Composable
fun Look(content: @Composable () -> Unit) = MaterialTheme(colors, shapes, texts, content)

@Composable
fun Symbol(@DrawableRes id: Int, tint: Color = Ink, size: Dp = 24.dp, label: String? = null) =
    Icon(painterResource(id), label, Modifier.size(size), tint)

/** A symbol without a text, so `label` says what it does. */
@Composable
fun SymbolButton(@DrawableRes id: Int, label: String, onClick: () -> Unit) =
    IconButton(onClick, Modifier.size(48.dp)) { Symbol(id, label = label) }

/** The symbol in front of a row or above a text. */
@Composable
fun Tile(@DrawableRes id: Int, modifier: Modifier = Modifier, tint: Color = Accent, size: Dp = 48.dp) =
    Box(modifier.size(size).background(Line, RoundedCornerShape(size / 4)), Alignment.Center) { Symbol(id, tint, size / 2) }

@Composable
fun MainButton(@StringRes text: Int, modifier: Modifier = Modifier, onClick: () -> Unit) =
    Button(onClick, modifier.heightIn(min = 56.dp), shape = Corners) { Text(stringResource(text), style = MaterialTheme.typography.labelLarge) }

/** Asks before something happens. While it is `busy`, the answer of the person is on its way. */
@Composable
fun Question(
    title: String, @StringRes yes: Int, close: () -> Unit, act: () -> Unit, color: Color = Accent, busy: Boolean = false, content: @Composable () -> Unit,
) {
    // The second tap of two must not answer what nobody has read yet.
    var new by remember { mutableStateOf(true) }
    LaunchedEffect(Unit) {
        delay(400)
        new = false
    }
    AlertDialog(
        { if (!busy && !new) close() },
        {
            TextButton({ if (!new) act() }, enabled = !busy) {
                if (busy) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) else Text(stringResource(yes), color = color)
            }
        },
        dismissButton = { TextButton({ if (!new) close() }) { Text(stringResource(R.string.cancel)) } },
        title = { Text(title, style = MaterialTheme.typography.headlineSmall) },
        text = { Column(Modifier.verticalScroll(rememberScrollState())) { content() } },
    )
}

/**
 * One page with its title. It stays narrow enough to read on wide screens. The
 * content goes on behind the bar at the bottom, so it ends `bottom` above the edge.
 */
@Composable
fun Sheet(
    title: String, back: (() -> Unit)? = null, corner: @Composable () -> Unit = {}, width: Dp = 600.dp,
    content: @Composable ColumnScope.(bottom: Dp) -> Unit,
) {
    // The keyboard is only for the dialogs, so the page behind them does not move.
    val edges = WindowInsets.systemBars.union(WindowInsets.displayCutout)
    Box(Modifier.fillMaxSize().windowInsetsPadding(edges.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)), Alignment.TopCenter) {
        Column(Modifier.widthIn(max = width).fillMaxSize()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp).heightIn(min = 64.dp), verticalAlignment = Alignment.CenterVertically) {
                if (back != null) SymbolButton(R.drawable.ic_back, stringResource(R.string.back), back)
                Text(
                    title,
                    Modifier.weight(1f).padding(start = if (back == null) 12.dp else 4.dp).semantics { heading() },
                    Ink,
                    style = if (back == null) MaterialTheme.typography.headlineMedium else MaterialTheme.typography.headlineSmall,
                )
                corner()
            }
            content(edges.asPaddingValues().calculateBottomPadding())
        }
    }
}
