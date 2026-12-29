package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LettersTest {
    private val sent = mutableListOf<String>()
    private val out = Outbox {
        sent += when (it) {
            is Input.Key -> (if (it.down) "+" else "-") + it.vk.toString(16)
            is Input.Text -> it.text
            else -> "$it"
        }
    }
    private val keys = ExtraKeys(out)
    private fun took() = sent.joinToString(" ").also { sent.clear() }
    private fun typist(alphabet: Alphabet = Alphabet.Qwerty) = Typist(alphabet, HOLD, keys)

    private fun Typist.key(use: Use) = caps.first { it.use == use }
    private fun Typist.down(id: Long, use: Use, now: Long) = key(use).let { down(id, it.x, it.y, now) }
    private fun Typist.tapped(use: Use, now: Long) {
        down(1, use, now)
        up(1, now + 60)
    }
    private val Cap.x get() = (left + right) / 2
    private val Cap.y get() = row + 0.5f
    private fun sign(sign: String) = Use.Write(sign)

    private fun everywhere(check: (String, Alphabet, List<Cap>) -> Unit) {
        for (alphabet in Alphabet.entries) for (side in Side.entries) check("$alphabet $side", alphabet, caps(alphabet, side))
    }

    @Test
    fun everyKeyIsWhereItIsSeen() = everywhere { where, _, caps ->
        assertEquals(where, (0 until LETTER_ROWS).toList(), caps.map { it.row }.distinct())
        for ((row, keys) in caps.groupBy { it.row }) {
            assertTrue("$where $row", keys.first().left > -0.001f && keys.last().right < 1.001f)
            keys.zipWithNext { one, next -> assertEquals("$where $row: no gap and nothing on top of each other", one.right, next.left, 0.001f) }
            assertTrue("$where $row: wide enough for a finger", keys.all { it.right - it.left > 0.07f })
        }
        for (cap in caps) assertEquals(where, cap, caps.at(cap.x, cap.y))
        assertEquals("$where: nothing twice", caps.size, caps.map { it.use }.distinct().size)
        for (use in listOf(Use.Delete, Use.Space, Use.Enter)) assertTrue("$where $use", caps.any { it.use == use })
    }

    @Test
    fun aPlaceBesideTheKeysBelongsToTheNextOne() {
        val caps = caps(Alphabet.Qwerty, Side.Letters)
        assertEquals(sign("a"), caps.at(0f, 1.5f)?.use)
        assertEquals(sign("l"), caps.at(1f, 1.5f)?.use)
        assertEquals("a little above", sign("q"), caps.at(0f, -0.5f)?.use)
        assertNull("far above", caps.at(0f, -1.5f))
        assertNull("far below", caps.at(0f, LETTER_ROWS + 1.5f))
    }

    @Test
    fun aScreenReaderCanSayEverySign() = everywhere { where, alphabet, caps ->
        val signs = caps.mapNotNull { (it.use as? Use.Write)?.sign }
        val silent = (signs + signs.flatMap { alphabet.more(it, false) }).filter { !it.single().isLetterOrDigit() && it !in SIGN_NAMES }
        assertTrue("$where: $silent", silent.isEmpty())
    }

    @Test
    fun theKeyboardFitsIntoEveryWindow() {
        for (height in 60..1400) assertTrue("$height", rowHeight(height.toFloat()) * (LETTER_ROWS + 1) + UNDER <= height + 0.01f)
        assertEquals("upright", 46f, rowHeight(900f))
        for (height in 300..480) assertTrue("half of the picture stays free at $height", rowHeight(height.toFloat()) * (LETTER_ROWS + 1) <= height / 2f + 0.01f)
    }

    @Test
    fun largeLettersAreThoseOfTheLanguage() {
        assertEquals("İ", Alphabet.Turkish.large("i"))
        assertEquals("I", Alphabet.Turkish.large("ı"))
        assertEquals("I", Alphabet.Qwerty.large("i"))
        assertEquals("ẞ", Alphabet.Qwertz.large("ß"))
        assertEquals("ı", Alphabet.Qwerty.more("i", false).first())
        assertEquals("not the usual I again", "İ", Alphabet.Qwerty.more("i", true).first())
        assertEquals("what people need there comes first", "ß", Alphabet.Qwertz.more("s", false).first())
        assertEquals("ç", Alphabet.Azerty.more("c", false).first())
        assertFalse("it has a key of its own", "ü" in Alphabet.Qwertz.more("u", false))
        assertFalse("ş" in Alphabet.Turkish.more("s", false))
    }

    @Test
    fun aTapWritesWhenTheFingerIsLifted() {
        val typist = typist()
        typist.down(1, sign("h"), 0)
        assertEquals("", took())
        typist.up(1, 60)
        typist.tapped(sign("i"), 200)
        typist.tapped(Use.Space, 400)
        typist.tapped(Use.Enter, 600)
        assertEquals("space and Enter also press buttons", "h i +20 -20 +d -d", took())
        assertTrue(typist.fingers.isEmpty())
    }

    @Test
    fun whoWritesFastLosesNothing() {
        val typist = typist()
        typist.down(1, sign("a"), 0)
        typist.down(2, sign("b"), 40)
        assertEquals("the next finger ends the one before", "a", took())
        typist.up(1, 60)
        typist.down(3, sign("c"), 80)
        typist.up(3, 90)
        typist.up(2, 100)
        assertEquals("in order, and each once", "b c", took())
    }

    @Test
    fun shiftCountsForOneLetterUntilItIsLocked() {
        val typist = typist()
        typist.tapped(Use.Shift, 0)
        assertTrue(typist.large)
        typist.tapped(sign("a"), 1000)
        typist.tapped(sign("b"), 1200)
        assertEquals("A b", took())
        typist.tapped(Use.Shift, 2000)
        typist.tapped(Use.Shift, 2200)
        assertEquals(Shift.Locked, typist.shift)
        typist.tapped(sign("a"), 3000)
        typist.tapped(sign("b"), 3200)
        typist.tapped(Use.Shift, 4000)
        typist.tapped(sign("c"), 5000)
        assertEquals("A B c", took())
        typist.tapped(Use.Shift, 6000)
        typist.tapped(Use.Shift, 7000)
        assertEquals("two slow taps turn it on and off", Shift.Off, typist.shift)
    }

    @Test
    fun aFingerThatStaysOnShiftWritesLargeLetters() {
        val typist = typist()
        typist.down(1, Use.Shift, 0)
        for ((n, letter) in listOf("a", "b").withIndex()) {
            typist.down(2, sign(letter), 100L + n * 200)
            typist.up(2, 160L + n * 200)
        }
        typist.up(1, 700)
        typist.tapped(sign("c"), 900)
        assertEquals("A B c", took())
    }

    @Test
    fun aFingerThatSlidesMeansTheKeyWhereItIsLifted() {
        val typist = typist()
        val (a, s) = typist.key(sign("a")) to typist.key(sign("s"))
        typist.down(1, a.x, a.y, 0)
        typist.move(1, a.right + (a.right - a.left) * 0.2f, a.y, 30)
        typist.up(1, 60)
        assertEquals("a little beside it is still the same", "a", took())
        typist.down(1, a.x, a.y, 100)
        typist.move(1, s.x, s.y, 130)
        typist.up(1, 160)
        assertEquals("s", took())
        typist.down(1, a.x, a.y, 200)
        typist.move(1, a.x, -3f, 230)
        typist.up(1, 260)
        assertEquals("off the keyboard means nothing", "", took())
        val delete = typist.key(Use.Delete)
        typist.down(1, a.x, a.y, 300)
        typist.move(1, delete.x, delete.y, 330)
        typist.up(1, 360)
        assertEquals("nobody deletes by sliding", "", took())
    }

    @Test
    fun holdingALetterOffersItsAccents() {
        val typist = typist()
        val e = typist.key(sign("e"))
        typist.down(1, e.x, e.y, 0)
        typist.pass(HOLD - 1)
        assertNull(typist.fingers.getValue(1).fan)
        typist.pass(HOLD)
        val fan = typist.fingers.getValue(1).fan!!
        assertEquals("", took())
        typist.up(1, HOLD + 10)
        assertEquals("the first one is above the finger", "é", took())
        typist.down(1, e.x, e.y, 2000)
        typist.move(1, fan.left(2) + fan.width / 2, e.y, 2000 + HOLD + 10)
        typist.up(1, 2000 + HOLD + 50)
        assertEquals(fan.all[2], took())
        typist.down(1, sign("q"), 4000)
        typist.up(1, 4000 + 3 * HOLD)
        assertEquals("nothing to offer, so it only writes later", "q", took())
    }

    @Test
    fun allAccentsHaveRoom() = everywhere { where, alphabet, caps ->
        for (cap in caps) {
            val all = (cap.use as? Use.Write)?.let { alphabet.more(it.sign, false) }.orEmpty()
            if (all.isEmpty()) continue
            val fan = fan(cap, all, 0.1f)
            for (n in all.indices) {
                assertTrue("$where $cap ${all[n]}", fan.left(n) > -0.001f && fan.left(n) + fan.width < 1.001f)
                assertEquals("$where $cap", n, fan.at(fan.left(n) + fan.width / 2))
            }
        }
    }

    @Test
    fun deleteActsAtOnceAndRepeats() {
        val typist = typist()
        typist.down(1, Use.Delete, 0)
        assertEquals("+8 -8", took())
        typist.pass(HOLD - 1)
        assertEquals("", took())
        typist.pass(HOLD)
        typist.pass(HOLD + 10)
        typist.pass(HOLD + 50)
        assertEquals("+8 -8 +8 -8", took())
        typist.up(1, HOLD + 60)
        assertEquals("", took())
        keys.hold(Vk.CTRL)
        val ctrl = Vk.CTRL.toString(16)
        typist.down(1, Use.Delete, 2000)
        typist.pass(2000 + HOLD)
        typist.up(1, 2010 + HOLD)
        assertEquals("Ctrl counts for all of it", "+$ctrl +8 -8 +8 -8 -$ctrl", took())
    }

    @Test
    fun heldKeysMakeShortcuts() {
        val typist = typist()
        val (ctrl, shift) = Vk.CTRL.toString(16) to Vk.SHIFT.toString(16)
        keys.hold(Vk.CTRL)
        typist.tapped(sign("c"), 0)
        assertEquals("+$ctrl +43 -43 -$ctrl", took())
        keys.hold(Vk.CTRL)
        typist.tapped(Use.Shift, 1000)
        typist.tapped(sign("z"), 2000)
        assertEquals("not Ctrl + Z", "+$ctrl +$shift +5a -5a -$shift -$ctrl", took())
        assertFalse(typist.large)
    }

    @Test
    fun theOtherSidesHaveTheSigns() {
        val typist = typist()
        typist.tapped(Use.Turn(Side.Signs), 0)
        typist.tapped(sign("7"), 200)
        typist.tapped(Use.Turn(Side.MoreSigns), 400)
        typist.tapped(sign("{"), 600)
        typist.tapped(Use.Turn(Side.Signs), 800)
        typist.tapped(Use.Turn(Side.Letters), 1000)
        typist.tapped(sign("x"), 1200)
        assertEquals("7 { x", took())
    }

    @Test
    fun whatTheSystemTakesAwayWritesNothing() {
        val typist = typist()
        typist.down(1, Use.Shift, 0)
        typist.down(2, sign("a"), 100)
        typist.up(2, 150)
        typist.down(2, sign("b"), 300)
        typist.cancel()
        typist.up(2, 400)
        typist.up(1, 400)
        assertEquals("A", took())
        assertEquals(Shift.Off, typist.shift)
        assertTrue(typist.fingers.isEmpty())
        typist.tapped(sign("c"), 1000)
        assertEquals("c", took())
    }

    private companion object {
        const val HOLD = 500L
    }
}
