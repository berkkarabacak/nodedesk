package dev.nodedesk.app

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit

/** What the person chose and what was explained already. It is the same after a restart. */
class Choices(private val saved: SharedPreferences) {
    var touchpad by mutableStateOf(saved.getBoolean("touchpad", false))
        private set
    var sound by mutableStateOf(saved.getBoolean("sound", true))
        private set
    var quality by mutableStateOf(Quality.entries.find { it.wire == saved.getString("quality", null) } ?: Quality.Auto)
        private set

    /** Where the round button is: on the right side or not, and how far down from 0 to 1. */
    var buttonRight by mutableStateOf(saved.getBoolean("buttonRight", true))
        private set
    var buttonDown by mutableFloatStateOf(saved.getFloat("buttonDown", 0.82f))
        private set

    fun touchpad(on: Boolean) {
        touchpad = on
        saved.edit { putBoolean("touchpad", on) }
    }

    fun sound(on: Boolean) {
        sound = on
        saved.edit { putBoolean("sound", on) }
    }

    /** Until the person turns it on again or starts the app again. */
    fun silence() {
        sound = false
    }

    fun quality(level: Quality) {
        quality = level
        saved.edit { putString("quality", level.wire) }
    }

    fun button(right: Boolean, down: Float) {
        buttonRight = right
        buttonDown = down
        saved.edit { putBoolean("buttonRight", right).putFloat("buttonDown", down) }
    }

    /** True if nobody has explained yet what the fingers do in the present mode. */
    fun newToFingers() = firstTime(if (touchpad) "touchpad" else "touch")

    /** True only the first time. */
    fun firstTime(what: String): Boolean {
        val first = !saved.getBoolean("knows.$what", false)
        if (first) saved.edit { putBoolean("knows.$what", true) }
        return first
    }
}
