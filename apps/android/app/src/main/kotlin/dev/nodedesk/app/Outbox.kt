package dev.nodedesk.app

import kotlin.math.abs

/** Milliseconds between two movements, for about 120 a second. */
private const val PAUSE = 8

/** The smallest turn of the wheel worth a message. 120 is one notch. */
private const val TURN = 6

/** Passes on what the hands do. Movements that come too fast are put together. */
class Outbox(private val send: (Input) -> Unit) {
    private var sentAt = Long.MIN_VALUE / 2
    private var place: Input.Move? = null
    private var nudge = Point(0f, 0f)
    private var wheel = Point(0f, 0f)

    /** Called when a click is complete. */
    var clicked = {}

    private val nudged get() = nudge.x.toInt() != 0 || nudge.y.toInt() != 0
    private val turned get() = abs(wheel.x) >= TURN || abs(wheel.y) >= TURN

    /** Something is still here and needs a [tick]. */
    val waiting get() = place != null || nudged || turned

    fun move(now: Long, x: Int, y: Int) {
        place = Input.Move(x, y)
        tick(now)
    }

    /** In pixels of the PC. */
    fun nudge(now: Long, by: Point) {
        nudge += by
        tick(now)
    }

    fun wheel(now: Long, by: Point) {
        wheel += by
        tick(now)
    }

    fun tick(now: Long) {
        if (waiting && now - sentAt >= PAUSE) {
            sentAt = now
            flush()
        }
    }

    fun press(button: Button, down: Boolean) {
        flush()
        send(Input.Press(button, down))
        if (!down) clicked()
    }

    fun click(button: Button) {
        press(button, true)
        press(button, false)
    }

    fun key(vk: Int, down: Boolean) {
        flush()
        send(Input.Key(vk, down))
    }

    fun text(text: String) {
        flush()
        send(Input.Text(text))
    }

    fun release() {
        place = null
        nudge = Point(0f, 0f)
        wheel = nudge
        send(Input.Release)
    }

    private fun flush() {
        place?.let(send)
        place = null
        if (nudged) {
            val (dx, dy) = nudge.x.toInt() to nudge.y.toInt()
            nudge -= Point(dx.toFloat(), dy.toFloat())
            send(Input.Nudge(dx, dy))
        }
        if (turned) {
            val (dx, dy) = wheel.x.toInt() to wheel.y.toInt()
            wheel -= Point(dx.toFloat(), dy.toFloat())
            send(Input.Wheel(dx, dy))
        }
    }
}
