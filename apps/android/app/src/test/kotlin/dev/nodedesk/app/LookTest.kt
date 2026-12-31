package dev.nodedesk.app

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.max
import kotlin.math.min

class LookTest {
    /** As the rules for accessible pages count it (WCAG). */
    private fun contrast(one: Color, other: Color): Float {
        val (a, b) = one.luminance() to other.luminance()
        return (max(a, b) + 0.05f) / (min(a, b) + 0.05f)
    }

    @Test
    fun everyTextCanBeRead() {
        check(Palette, DarkMeanings)
        check(Daylight, LightMeanings)
    }

    private fun check(colors: ColorScheme, meanings: Meanings) = with(colors) {
        assertEquals("the rule itself", 21f, contrast(Color.White, Color.Black), 0.01f)
        val pages = mapOf(
            "background" to background, "surface" to surface, "dim" to surfaceDim, "bright" to surfaceBright,
            "lowest" to surfaceContainerLowest, "low" to surfaceContainerLow, "container" to surfaceContainer,
            "high" to surfaceContainerHigh, "highest" to surfaceContainerHighest, "variant" to surfaceVariant,
        )
        val texts = mapOf(
            "onBackground" to onBackground, "onSurface" to onSurface, "onSurfaceVariant" to onSurfaceVariant,
            "primary" to primary, "secondary" to secondary, "tertiary" to tertiary, "error" to error,
            "online" to meanings.online.color, "warning" to meanings.warning.color, "microphone" to meanings.microphone.color,
        )
        val pairs = buildMap {
            for ((page, back) in pages) for ((text, color) in texts) put("$text on $page", color to back)
            put("on primary", onPrimary to primary)
            put("on the container of primary", onPrimaryContainer to primaryContainer)
            put("on secondary", onSecondary to secondary)
            put("on the container of secondary", onSecondaryContainer to secondaryContainer)
            put("on tertiary", onTertiary to tertiary)
            put("on the container of tertiary", onTertiaryContainer to tertiaryContainer)
            put("on error", onError to error)
            put("on the container of error", onErrorContainer to errorContainer)
            put("on the opposite", inverseOnSurface to inverseSurface)
            put("primary on the opposite", inversePrimary to inverseSurface)
            for ((name, state) in mapOf("online" to meanings.online, "warning" to meanings.warning, "microphone" to meanings.microphone)) {
                put("$name in its container", state.color to state.container)
                put("on $name", state.on to state.color)
            }
            put("the button of Google", GOOGLE_INK to GOOGLE_BACK)
        }
        val bad = pairs.mapValues { (_, pair) -> contrast(pair.first, pair.second) }.filterValues { it < 4.5f }
        assertTrue("too weak: $bad", bad.isEmpty())
    }

    @Test
    fun linesCanBeSeen() = listOf(Palette, Daylight).forEach { assertTrue(contrast(it.outline, it.surfaceContainerHigh) >= 3) }

    /** Whatever the PC shows behind it. */
    @Test
    fun theLettersOfTheSeeThroughKeyboardCanAlwaysBeRead() {
        val greys = (0..255 step 5).map { Color(it, it, it) }
        for (percent in 0..100 step 5) for (picture in greys + Clear.sample) {
            val through = percent / 100f
            val behind = Clear.key(through).compositeOver(Clear.back(through).compositeOver(picture))
            for (back in listOf(behind, Clear.pressed.compositeOver(behind))) {
                val best = max(contrast(Clear.ink, back), contrast(Clear.edge, back))
                assertTrue("$percent % on $picture: $best", best >= 4.5f)
            }
        }
        assertTrue("the letter above a finger", contrast(Clear.ink, Clear.bubble) >= 4.5f)
        assertTrue("at first one sees through it", Clear.back(0.8f).alpha < 0.3f)
        assertTrue("and nearly nothing at 0", Clear.back(0f).alpha > 0.9f)
    }

    @Test
    fun aGroupIsRoundOutsideOnly() {
        fun corners(count: Int) = (0 until count).map { corner(it, count) }
        assertEquals("alone", listOf(Corner(18.dp, 18.dp)), corners(1))
        assertEquals(listOf(Corner(18.dp, 0.dp), Corner(0.dp, 18.dp)), corners(2))
        assertEquals(listOf(Corner(18.dp, 0.dp), Corner(0.dp, 0.dp), Corner(0.dp, 0.dp), Corner(0.dp, 18.dp)), corners(4))
    }

    @Test
    fun aSliderStopsAtRoundNumbers() {
        val range = 0.5f..3f
        assertEquals("0.75 to 2.75", 9, stops(range, 0.25f))
        assertEquals(0, stops(0f..1f, 1f))
        assertEquals(1.25f, snap(1.2f, range, 0.25f))
        assertEquals("nothing beyond the ends", listOf(0.5f, 3f), listOf(-7f, 99f).map { snap(it, range, 0.25f) })
        // Written down and read again it is still the same number.
        val hold = 0.25f..1f
        assertEquals((0..15).map { (25 + 5 * it) / 100f }, (0..15).map { snap(0.25f + it * 0.05f, hold, 0.05f) })
    }
}
