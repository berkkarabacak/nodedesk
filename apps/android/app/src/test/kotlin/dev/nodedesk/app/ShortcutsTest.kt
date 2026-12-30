package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs
import kotlin.random.Random

/** Where the round button and its shortcuts stand. Everything is in dp here, unless a test says otherwise. */
class ShortcutsTest {
    private fun want(width: Int, height: Int, count: Int = 2, right: Boolean = true, down: Float = 0.82f, round: Int = 52) =
        Wanted(width.toFloat(), height.toFloat(), round.toFloat(), 1f, count, right, down)

    private val Box.x get() = (left + right) / 2
    private val Box.y get() = (top + bottom) / 2

    /** What is always true. */
    private fun check(what: String, want: Wanted, group: Cluster, taken: List<Box> = emptyList()) {
        val room = Box(0f, 0f, want.width, want.height)
        val all = group.all
        for (one in all) {
            assertTrue("$what: $one is in the room", one.left >= -0.01f && one.top >= -0.01f && one.right <= room.right + 0.01f && one.bottom <= room.bottom + 0.01f)
            for (there in taken) assertFalse("$what: $one is on $there", one.meets(there))
        }
        for (one in group.shortcuts) assertEquals("$what: as large as a finger", BUTTON * want.dp, minOf(one.width, one.height), 0.01f)
        // So much larger that two of them just do not touch.
        val gap = BETWEEN * want.dp / 2 - 0.1f
        fun Box.wider() = Box(left - gap, top - gap, right + gap, bottom + gap)
        for ((n, one) in all.withIndex()) for (other in all.drop(n + 1)) assertFalse("$what: $one is too near to $other", one.wider().meets(other.wider()))
    }

    @Test
    fun theyLeadAwayFromTheNearestEdge() {
        for (right in listOf(true, false)) for ((down, up) in listOf(0f to false, 0.3f to false, 0.7f to true, 1f to true)) for (count in 1..3) {
            val want = want(390, 800, count, right, down)
            val group = cluster(want, emptyList())!!
            val what = "right $right, down $down, $count"
            check(what, want, group)
            assertEquals(what, count, group.shortcuts.size)
            assertEquals("$what: the round button is where the person has put it", down * (800 - 52), group.round.top, 0.01f)
            assertEquals(what, if (right) 390f else 52f, group.round.right, 0.01f)
            // Along the edge, where they cover the least, and the first one is the nearest.
            assertTrue(what, group.shortcuts.all { abs(it.x - group.round.x) < 0.01f })
            val far = group.shortcuts.map { (group.round.y - it.y) * if (up) 1 else -1 }
            assertEquals(what, (0 until count).map { 58f + it * 56 }, far)
        }
    }

    @Test
    fun theButtonOnlyMovesAsFarAsItHasTo() {
        val want = want(700, 200, 2, down = 1f)
        assertEquals("they fit as they are", 148f, cluster(want, emptyList())!!.round.top, 0.01f)
        val middle = cluster(want.copy(down = 0.6f), emptyList())!!
        assertEquals("two have no room above it before it goes a bit down", 112f, middle.round.top, 0.01f)
        check("middle", want, middle)
    }

    @Test
    fun aLowRoomGetsAnotherShape() {
        // A phone that lies with its keyboard open.
        val square = want(800, 134, 3)
        val group = cluster(square, emptyList())!!
        check("square", square, group)
        assertEquals(3, group.shortcuts.size)
        assertEquals("two beside two", 108f, group.hull.width, 0.01f)
        assertTrue("the first one is still above", abs(group.shortcuts[0].x - group.round.x) < 0.01f && group.shortcuts[0].y < group.round.y)
        val line = want(800, 60, 3, right = false)
        val low = cluster(line, emptyList())!!
        check("line", line, low)
        assertTrue("to the middle", low.shortcuts.size == 3 && low.shortcuts.zipWithNext().all { (one, next) -> next.x - one.x == 56f } && low.round.left == 0f)
        // Even less.
        assertEquals("the last ones are left out", 1, cluster(want(110, 60, 3), emptyList())!!.shortcuts.size)
        assertEquals("the round button alone", 0, cluster(want(100, 60, 3), emptyList())!!.shortcuts.size)
        assertNull("there is no room for any", cluster(want(800, 47, 3), emptyList()))
        assertNull(cluster(want(40, 300, 0), emptyList()))
    }

    @Test
    fun everySizeOfTheRoundButtonFits() {
        for (size in ButtonSize.entries) for (right in listOf(true, false)) for ((width, height) in listOf(390 to 800, 800 to 134, 800 to 70)) {
            val want = want(width, height, 3, right, 1f, size.dp)
            val group = cluster(want, emptyList())!!
            check("$size $right $width", want, group)
            assertEquals("$size $width", 3, group.shortcuts.size)
            assertEquals("at the edge", 0f, if (right) width - group.hull.right else group.hull.left, 0.01f)
        }
    }

    @Test
    fun aLargeRoundButtonBecomesSmallerBeforeItDisappears() {
        val want = want(620, 50, 2, round = 64)
        val group = cluster(want, emptyList())!!
        check("low", want, group)
        assertEquals(BUTTON.toFloat(), group.round.width, 0.01f)
        assertEquals("with both shortcuts", 2, group.shortcuts.size)
        assertEquals("as large as it was, if there is room", 64f, cluster(want.copy(height = 64f), emptyList())!!.round.width, 0.01f)
    }

    @Test
    fun theFieldStaysFree() {
        // Upright, the button at its usual place, and the field right below it.
        val want = want(390, 480, 2)
        val field = Box(20f, 300f, 380f, 380f)
        val group = cluster(want, null, listOf(field))!!
        check("field", want, group, listOf(field))
        assertEquals("nothing is missing", 2, group.shortcuts.size)
        assertEquals("on the same side", 390f, group.round.right, 0.01f)
        assertEquals("right above it", 299f, group.round.bottom, 0.01f)
        // Nearer to its place below the field, and then the group is on the other side of it.
        val low = cluster(want.copy(height = 560f), null, listOf(field))!!
        assertTrue("$low", low.hull.top > 380 && low.shortcuts.size == 2)
        // The field takes one whole side.
        val side = Box(200f, 0f, 390f, 480f)
        val other = cluster(want, null, listOf(side))!!
        assertEquals("the other side of the phone", 0f, other.round.left, 0.01f)
        assertEquals(2, other.shortcuts.size)
    }

    @Test
    fun aPageThatFillsThePhoneLeavesItsLineFree() {
        val want = want(700, 134, 2)
        val page = Box(-100f, -300f, 900f, 500f)
        val line = Box(-100f, 80f, 900f, 120f)
        val near = Box(200f, 80f, 360f, 120f)
        val above = cluster(want, null, listOf(page, line, near))!!
        check("line", want, above, listOf(line, near))
        assertEquals("in a line above it", 2, above.shortcuts.size)
        // The line is in the middle, so nothing fits above or below it.
        val middle = line.copy(top = 45f, bottom = 85f)
        val beside = cluster(want, null, listOf(page, middle, near.copy(top = 45f, bottom = 85f)))!!
        check("near", want, beside, listOf(near.copy(top = 45f, bottom = 85f)))
        // Everything is where somebody types.
        assertNull("the key row closes the keyboard", cluster(want(200, 60), null, listOf(page, page, page)))
    }

    /** With a field that leaves room for only one of them, less of the field stays free. */
    @Test
    fun noShortcutIsLeftOutWhileOneLineCanStayFree() {
        val want = want(390, 200, 3)
        val field = Box(60f, 0f, 390f, 170f)
        val line = Box(60f, 50f, 330f, 70f)
        assertTrue("the whole field takes the room", cluster(want, listOf(field))!!.shortcuts.size < 3)
        val group = cluster(want, null, listOf(field, line))!!
        check("line", want, group, listOf(line))
        assertEquals("all of them are there", 3, group.shortcuts.size)
        // If the line leaves no room either, the whole field is worth more.
        assertEquals(cluster(want, listOf(field)), cluster(want, null, listOf(field, field)))
    }

    @Test
    fun theGroupStaysAsItIsWhileAFingerMovesIt() {
        val want = want(390, 800, 3)
        val group = cluster(want, emptyList())!!
        for ((x, y) in listOf(195f to 400f, 0f to 0f, 390f to 800f, 10f to 790f, 380f to 5f)) {
            val taken = group.taken(x, y, 390f, 800f)
            check("$x $y", want, taken)
            val (before, now) = group.shortcuts to taken.shortcuts
            assertEquals("the same side and the same shape", before.map { it.x - group.round.x to it.y - group.round.y }, now.map { it.x - taken.round.x to it.y - taken.round.y })
        }
        val middle = group.taken(195f, 400f, 390f, 800f)
        assertEquals("under the finger", 195f to 400f, middle.round.x to middle.round.y)
    }

    @Test
    fun theSignOfTheMicrophoneStaysFree() {
        // A phone that lies, without a camera at the edge: the sign is beside the picture, near the upper end of the left edge.
        val sign = Box(10f, 24f, 58f, 72f)
        for (down in listOf(0f, 0.1f, 0.3f, 0.5f)) for (count in 0..3) {
            val want = want(800, 390, count, right = false, down = down)
            val group = cluster(want, sign, emptyList())!!
            check("$down $count", want, group, listOf(sign))
            assertEquals("$down", count, group.shortcuts.size)
            assertEquals("the side of the person", 0f, group.round.left, 0.01f)
        }
        // On the picture, in the middle of the upper edge.
        val middle = Box(384f, 0f, 416f, 32f)
        assertEquals("far away", cluster(want(800, 390), emptyList()), cluster(want(800, 390), middle, emptyList()))
        // In a tiny window the button is worth more than the place of the sign, which is drawn on top.
        val tiny = Box(0f, 0f, 100f, 60f)
        assertNotNull(cluster(want(90, 56), tiny, emptyList()))
    }

    /** Windows, places, fields and signs at random. */
    @Test
    fun nothingIsEverCoveredThatHasToStayFree() {
        val random = Random(11)
        var typing = 0
        var gone = 0
        repeat(20_000) {
            val dp = 1f + random.nextFloat() * 3
            fun box(least: Int, most: Int, room: Wanted): Box {
                val (x, y) = (random.nextFloat() * 1.2f - 0.2f) * room.width to (random.nextFloat() * 1.2f - 0.2f) * room.height
                return Box(x, y, x + random.nextInt(least, most) * dp, y + random.nextInt(least, most) * dp)
            }
            val want = Wanted(
                random.nextInt(64, 1000) * dp, random.nextInt(50, 1000) * dp, ButtonSize.entries.random(random).dp * dp, dp, random.nextInt(4),
                random.nextBoolean(), random.nextFloat(),
            )
            val said = "$want"
            assertNotNull(said, cluster(want, null, emptyList()))
            val sign = box(24, 49, want).takeIf { random.nextBoolean() }
            cluster(want, listOfNotNull(sign))?.let { check(said, want, it, listOfNotNull(sign)) }
            val field = box(10, 600, want)
            val near = field.copy(top = maxOf(field.top, field.y - 10 * dp), bottom = minOf(field.bottom, field.y + 10 * dp))
            val group = cluster(want, sign, listOf(field, near))
            typing++
            if (group == null) gone++ else check("$said $field $sign", want, group, listOf(near) + listOfNotNull(sign))
            // The whole field stays free if all of them find room then, and none is left out that could be there.
            val whole = cluster(want, listOfNotNull(sign, field))
            if (whole?.shortcuts?.size == want.count && whole.round.width == want.round) assertEquals(said, whole, group)
            for (one in listOfNotNull(whole, cluster(want, listOfNotNull(sign, near))))
                assertTrue(said, group!!.shortcuts.size >= one.shortcuts.size || group.round.width > one.round.width)
        }
        assertTrue("$gone of $typing", gone < typing / 20)
    }

    // What there is

    @Test
    fun theBarHasTheShortcutsThatItLacksAndNothingTwice() {
        val all = listOf(Tool.Keyboard, Tool.RightClick, Tool.Mode, Tool.Talk, Tool.Microphone)
        assertEquals("five and the menu", all, fitting(FIRST_TOOLS, FIRST_SHORTCUTS, 324f))
        assertEquals("the others make room", listOf(Tool.Keyboard, Tool.RightClick, Tool.Talk, Tool.Microphone), fitting(FIRST_TOOLS, FIRST_SHORTCUTS, 323f))
        assertEquals(listOf(Tool.Keyboard, Tool.Talk), fitting(FIRST_TOOLS, FIRST_SHORTCUTS, 168f))
        assertEquals("it keeps the place that the person gave it", listOf(Tool.Microphone, Tool.Keyboard, Tool.Talk), fitting(listOf(Tool.Microphone, Tool.Keyboard), FIRST_SHORTCUTS, 400f))
        assertEquals("the keyboard stays too", listOf(Tool.Keyboard, Tool.Paste, Tool.Fill), fitting(FIRST_TOOLS, listOf(Tool.Paste, Tool.Fill), 220f))
        for (width in 60..700 step 4) for (count in 0..MOST_SHORTCUTS) for (bar in listOf(FIRST_TOOLS, Tool.entries.toList(), listOf(Tool.Keyboard))) {
            val shortcuts = SHORTCUTS.take(count)
            val fits = fitting(bar, shortcuts, width.toFloat())
            assertEquals("$width", fits.distinct(), fits)
            assertTrue("$width: $fits", fits.size == 1 || (fits.size + 1) * 52 - 4 + 16 <= width)
            if (width >= 272) assertTrue("$width: $fits", fits.containsAll(shortcuts) && Tool.Keyboard in fits)
        }
    }

    @Test
    fun aShortcutThatThePcCannotUseIsNotThere() {
        assertEquals(FIRST_SHORTCUTS, usable(FIRST_SHORTCUTS, helper = false, files = false, microphone = true))
        assertEquals("whoever speaks is typed there", listOf(Tool.Keyboard, Tool.Talk), usable(FIRST_SHORTCUTS, helper = false, files = false, microphone = false))
        assertEquals("the others need nothing", SHORTCUTS - Tool.Microphone, usable(SHORTCUTS, helper = false, files = false, microphone = false))
    }

    @Test
    fun ownShortcutsStandThereLikeTheOthers() {
        val (one, other) = Mine(1, "Notes", emptySet(), 'K'.code) to Mine(2, "Build", emptySet(), 'B'.code)
        val chosen = listOf(one, Tool.Keyboard, other)
        assertEquals("every PC takes keys", chosen, usable(chosen, helper = false, files = false, microphone = false))
        assertEquals(FIRST_TOOLS + one + other, fitting(FIRST_TOOLS, chosen, 400f))
        assertEquals("the others make room", listOf(Tool.Keyboard, one, other), fitting(FIRST_TOOLS, chosen, 220f))
    }

    // Where somebody types

    private fun view(keyboard: Float = 0f) = Viewport().apply {
        screen(2000, 1000)
        val whole = Box(0f, 0f, 1000f, 2000f)
        room(whole, whole.copy(bottom = 2000 - keyboard))
        picture(2000, 1000)
    }

    @Test
    fun theFieldComesFirstThenItsLineThenThePlaceThatWasTapped() {
        val view = view(1000f)
        // The picture is 1000 wide and 500 high now, and begins at 250.
        val area = Area(EDGE / 10, EDGE / 5, EDGE / 2, EDGE * 2 / 5)
        val (field, line, near) = view.typed(area, EDGE / 4, EDGE * 3 / 10, 10f, 1f)
        fun same(box: Box, left: Int, top: Int, right: Int, bottom: Int) =
            listOf(left - box.left, top - box.top, right - box.right, bottom - box.bottom).forEach { assertEquals("$box", 0f, it, 0.1f) }
        same(field, 90, 340, 510, 460)
        same(line, 90, 380, 510, 420)
        same(near, 170, 380, 330, 420)
        // The PC does not know the field, so all of the line counts.
        val (row, place) = view.typed(null, EDGE / 4, EDGE * 3 / 10, 10f, 1f)
        same(row, 0, 380, 1000, 420)
        same(place, 170, 380, 330, 420)
        // The picture moves, and the field with it.
        view.zoom(2f, 0f, 500f)
        same(view.typed(area, 0, 0, 0f, 1f)[0], 200, 200, 1000, 400)
    }

    /** Everything together: the PC says which field was hit, the keyboard and the key row take their part, and the group makes room. */
    @Test
    fun overTheKeyboardTheGroupIsNeitherOnTheKeyRowNorOnTheField() {
        for (lying in listOf(false, true)) for (right in listOf(true, false)) for (line in 0..9) for (part in 1..9 step 2) {
            val view = Viewport().apply { screen(1920, 1200) }
            val whole = if (lying) Box(0f, 0f, 904f, 406f) else Box(0f, 0f, 406f, 904f)
            // The keyboard and the row above it.
            val free = whole.copy(bottom = whole.bottom - if (lying) 256 else 340)
            view.room(whole, whole)
            view.picture(1920, 1200)
            view.room(whole, free)
            fun at(tenth: Int) = EDGE * tenth / 10
            val area = Area(at(part) - 5000, at(line) + 1000, at(part) + 5000, at(line) + 3000)
            view.reveal(area, at(part), at(line) + 2000, 12f, MARGIN)
            val typed = view.typed(area, at(part), at(line) + 2000, 12f, 1f)
            val want = want(free.width.toInt(), free.height.toInt(), 2, right)
            val group = cluster(want, null, typed)
            assertNotNull("lying $lying, right $right, line $line, $part", group)
            check("lying $lying, right $right, line $line, $part", want, group!!, listOf(typed[0]))
            assertEquals("lying $lying, right $right, line $line, $part", 2, group.shortcuts.size)
        }
    }
}
