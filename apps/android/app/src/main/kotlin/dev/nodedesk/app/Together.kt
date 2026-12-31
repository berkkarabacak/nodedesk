package dev.nodedesk.app

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject

/** So long nothing more is changed before the account hears of it. A slider says a new value for every step. */
private const val REST = 600L

/**
 * The settings of the person are the same on all their phones, see "Shared settings" in docs/one-app.md. [around] does
 * something that may change them, and what follows from that.
 */
class Together(private val engine: Engine, private val choices: Choices, private val clock: Clock, private val around: (() -> Unit) -> Unit) {
    /** This phone takes part. */
    var on by mutableStateOf(true)
        private set

    private val unsaid = mutableMapOf<String, Any?>()
    private var wait: () -> Unit = {}

    init {
        choices.tell = {
            unsaid += it
            wait()
            wait = clock.later(REST, ::flush)
        }
    }

    /** What was changed goes to the account now. */
    fun flush() {
        wait()
        if (unsaid.isEmpty()) return
        val changes = JSONObject()
        for ((name, value) in unsaid) changes.put(name, value ?: JSONObject.NULL)
        unsaid.clear()
        engine.keepSettings(changes.toString())
    }

    /** Something in the account is different, or the app has just begun. */
    fun look() {
        // First, so that nothing older takes the place of what the person has just changed. A phone that joins asks what is
        // there before it says anything.
        if (choices.joined) flush() else unsaid.clear()
        val now = JSONObject(engine.settings())
        on = now.optBoolean("on", true)
        if (now.has("all")) around { choices.take(now.optJSONObject("all")) }
    }

    /** The person wants the same settings everywhere, or others on this phone. */
    fun turn(on: Boolean) {
        flush()
        this.on = on
        engine.shareSettings(on)
    }
}
