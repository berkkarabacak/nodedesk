package dev.nodedesk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

class TapeTest {
    /** Gives one piece after the other, each full of its number. */
    private class FakeSound : Sound {
        val pieces = LinkedBlockingQueue<Int>()
        val closed = CountDownLatch(1)
        override fun read(piece: ByteArray): Boolean {
            val number = pieces.take()
            piece.fill(number.toByte())
            return number >= 0
        }

        override fun close() = closed.countDown()
    }

    /** What a service gets. After [most] pieces it has ended. */
    private class Out(private val most: Int = Int.MAX_VALUE) : ByteArrayOutputStream() {
        val done = CountDownLatch(1)
        val numbers get() = synchronized(this) { toByteArray().toList().chunked(PIECE_BYTES).map { it[0].toInt() } }
        override fun write(bytes: ByteArray) {
            if (numbers.size >= most) throw IOException("closed")
            write(bytes, 0, bytes.size)
        }

        override fun close() = done.countDown()
        fun ends() = assertTrue(done.await(5, TimeUnit.SECONDS))
    }

    private fun until(what: () -> Boolean) {
        val end = System.nanoTime() + 5_000_000_000
        while (!what()) {
            assertTrue("it never came", System.nanoTime() < end)
            Thread.sleep(2)
        }
    }

    private val sound = FakeSound()
    private val tape = Tape(sound) {}
    private fun say(vararg numbers: Int) = numbers.forEach(sound.pieces::add)

    @Test
    fun whatIsSaidBetweenTwoServicesIsNotLost() {
        val first = Out(most = 2)
        tape.play(first)
        say(1, 2, 3)
        first.ends()
        tape.trust()
        assertEquals(listOf(1, 2), first.numbers)
        assertTrue(tape.more)
        say(4)
        val second = Out()
        tape.play(second)
        until { second.numbers.size == 2 }
        assertEquals("not even the piece on which the first one ended", listOf(3, 4), second.numbers)
        assertFalse(tape.more)
        tape.drop()
    }

    /** It ends after a silence, and just then a word begins. */
    @Test
    fun theLastMomentGoesToTheNextServiceAgain() {
        val first = Out()
        tape.play(first)
        tape.trust()
        say(*(1..100).toList().toIntArray())
        until { first.numbers.size == 100 }
        Thread.sleep(50)
        val second = Out()
        tape.play(second)
        say(101)
        until { second.numbers.lastOrNull() == 101 }
        assertEquals((71..101).toList(), second.numbers)
        tape.drop()
    }

    @Test
    fun aServiceThatUnderstandsNothingHasGotItInVain() {
        val first = Out(most = 2)
        tape.play(first)
        say(1, 2, 3)
        first.ends()
        val second = Out()
        tape.play(second)
        until { second.numbers.size == 3 }
        assertEquals(listOf(1, 2, 3), second.numbers)
        tape.drop()
    }

    @Test
    fun afterTheEndTheRestStillGoesOut() {
        say(1, 2)
        until { tape.more && sound.pieces.isEmpty() }
        tape.finish()
        say(3)
        assertTrue(sound.closed.await(5, TimeUnit.SECONDS))
        val out = Out()
        tape.play(out)
        out.ends()
        assertEquals(listOf(1, 2), out.numbers.take(2))
    }

    @Test
    fun droppedMeansThatNobodyGetsAnything() {
        say(1)
        until { tape.more }
        tape.drop()
        say(2)
        assertTrue("the microphone is free again", sound.closed.await(5, TimeUnit.SECONDS))
        val out = Out()
        tape.play(out)
        out.ends()
        assertEquals(emptyList<Int>(), out.numbers)
        assertFalse(tape.more)
    }

    @Test
    fun aMicrophoneThatEndsEndsTheTape() {
        val out = Out()
        tape.play(out)
        say(1, -1)
        out.ends()
        assertEquals(listOf(1), out.numbers)
    }

    @Test
    fun loudIsLoud() {
        val quiet = ByteArray(PIECE_BYTES)
        assertEquals(0f, loudness(quiet))
        val full = ByteArray(PIECE_BYTES) { if (it % 2 == 0) 0 else 0x60 }
        assertEquals(1f, loudness(full))
        val some = ByteArray(PIECE_BYTES) { if (it % 2 == 0) 0 else 4 }
        assertTrue(loudness(some) in 0.3f..0.8f)
    }
}
