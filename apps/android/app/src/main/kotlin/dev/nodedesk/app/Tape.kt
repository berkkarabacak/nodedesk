package dev.nodedesk.app

import java.io.IOException
import java.io.OutputStream
import kotlin.concurrent.thread
import kotlin.math.log10
import kotlin.math.sqrt

// The speech service of a phone ends after a sentence. So that nobody notices, NodeDesk listens by itself from the first
// tap to the second and passes the sound on to the service, as often as that begins anew. It is only kept in memory.

/** So the sound is: one channel with 16 bits. */
const val RATE = 16_000

/** One piece lasts so many milliseconds. */
const val PIECE = 20
const val PIECE_BYTES = RATE / 1000 * PIECE * 2

/** So many pieces wait at most. The oldest ones get lost first. */
private const val MOST_PIECES = 30_000 / PIECE

/** A service that works may still miss a word that begins just when it ends. So many pieces go to the next one again, if it understood nothing in them. */
private const val AGAIN_PIECES = 600 / PIECE

/** What counts as quiet and as loud, in decibels below the loudest. */
private const val SOFT = -55.0
private const val STRONG = -15.0

/** From here on somebody probably speaks. */
private const val SPEAKS = 0.45f

/** A microphone, or something that pretends to be one. */
interface Sound {
    /** Fills the whole piece and waits for it. `false` if there is nothing more. */
    fun read(piece: ByteArray): Boolean
    fun close()
}

/** How loud a piece is, from 0 to 1. */
fun loudness(piece: ByteArray): Float {
    var sum = 0.0
    for (at in 0 until piece.size - 1 step 2) {
        val one = ((piece[at + 1].toInt() shl 8) or (piece[at].toInt() and 0xff)) / 32768.0
        sum += one * one
    }
    val rms = sqrt(sum / (piece.size / 2))
    return if (rms <= 0) 0f else ((20 * log10(rms) - SOFT) / (STRONG - SOFT)).toFloat().coerceIn(0f, 1f)
}

/** Takes up [sound] until [finish] or [drop]. [loud] is called for every piece, on another thread. */
class Tape(private val sound: Sound, private val loud: (Float) -> Unit) {
    private val lock = Object()
    private val waiting = ArrayDeque<ByteArray>()

    /** What a service has got without having understood anything in it. The next service gets it again. */
    private val given = ArrayDeque<ByteArray>()
    private var trusted = false

    /** Nothing more is taken up. */
    private var over = false
    private var gone = false

    /** Counts the services that got something. Only the newest one gets more. */
    private var turn = 0
    private var spoke = 0

    /** Somebody has spoken for so many milliseconds since the last [play]. */
    val spoken get() = synchronized(lock) { spoke * PIECE }

    /** Something waits that no service has got. */
    val more get() = synchronized(lock) { !gone && waiting.isNotEmpty() }

    init {
        thread(name = "speech in") {
            while (true) {
                val piece = ByteArray(PIECE_BYTES)
                if (synchronized(lock) { over } || !sound.read(piece)) break
                val level = loudness(piece)
                synchronized(lock) {
                    waiting += piece
                    if (waiting.size > MOST_PIECES) waiting.removeFirst()
                    if (level >= SPEAKS) spoke++
                    lock.notifyAll()
                }
                loud(level)
            }
            sound.close()
            synchronized(lock) {
                over = true
                lock.notifyAll()
            }
        }
    }

    /** The service has understood what it got until now, so that is not given twice. */
    fun trust() = synchronized(lock) {
        trusted = true
        given.clear()
    }

    /** From now on [out] gets everything. It is closed after the last piece. */
    fun play(out: OutputStream) {
        val mine = synchronized(lock) {
            while (given.isNotEmpty()) waiting.addFirst(given.removeLast())
            spoke = 0
            lock.notifyAll()
            ++turn
        }
        thread(name = "speech out") {
            try {
                while (true) {
                    val piece = synchronized(lock) {
                        while (turn == mine && !gone && !over && waiting.isEmpty()) lock.wait()
                        if (turn != mine || gone) null else waiting.removeFirstOrNull()
                    } ?: break
                    try {
                        out.write(piece)
                    } catch (_: IOException) {
                        // The service has ended. This piece is for the next one.
                        synchronized(lock) { if (!gone) waiting.addFirst(piece) }
                        break
                    }
                    synchronized(lock) {
                        if (turn == mine) {
                            given += piece
                            while (given.size > if (trusted) AGAIN_PIECES else MOST_PIECES) given.removeFirst()
                        }
                    }
                }
            } finally {
                runCatching { out.close() }
            }
        }
    }

    /** Takes up nothing more. What was said until now still goes to the service. */
    fun finish() = synchronized(lock) {
        over = true
        lock.notifyAll()
    }

    /** Forgets everything. */
    fun drop() = synchronized(lock) {
        over = true
        gone = true
        waiting.clear()
        given.clear()
        lock.notifyAll()
    }
}
