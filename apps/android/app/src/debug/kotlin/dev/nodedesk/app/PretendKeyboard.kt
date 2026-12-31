package dev.nodedesk.app

import android.graphics.Color
import android.inputmethodservice.InputMethodService
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.TextView

/** So long the app has for one key. Starting the keyboard again takes 150 ms, and twice that while the phone is busy. */
private const val KEY = 400L

/**
 * A phone's keyboard without keys. It writes what [Orders] says, in the way of the usual ones: words can still change,
 * Shift is a key that counts for the next letter, and a keyboard that starts again knows nothing of its Shift.
 * So a script can write without knowing where the keys of a certain keyboard are.
 */
class PretendKeyboard : InputMethodService() {
    private val hand = Handler(Looper.getMainLooper())
    private var word = ""
    private var large = false
    private var held = 0

    override fun onCreate() {
        super.onCreate()
        shown = this
    }

    override fun onDestroy() {
        shown = null
        ready = false
        super.onDestroy()
    }

    // The app has to see a keyboard, otherwise it stops waiting for one.
    override fun onCreateInputView(): View = TextView(this).apply {
        text = getString(applicationInfo.labelRes)
        gravity = Gravity.CENTER
        minHeight = (240 * resources.displayMetrics.density).toInt()
        setBackgroundColor(Color.LTGRAY)
    }

    /** One of a new simulated phone hides if that says that it has a real keyboard. */
    override fun onEvaluateInputViewShown(): Boolean {
        super.onEvaluateInputViewShown()
        return true
    }

    override fun onStartInputView(editorInfo: EditorInfo?, restarting: Boolean) {
        ready = true
        waits?.let(::write)
        waits = null
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        ready = false
    }

    override fun onStartInput(attribute: EditorInfo?, restarting: Boolean) {
        word = ""
        large = false
        held = 0
    }

    /**
     * What to do, with spaces between: `a` writes a letter, `=Hello` puts this in place of the last word, `+SHIFT_LEFT`
     * presses a key, `-SHIFT_LEFT` lets it go, and `DPAD_LEFT` does both. After Shift the next letter is a large one.
     */
    private fun write(what: String) = what.split(' ').forEachIndexed { n, one -> hand.postDelayed({ step(one) }, n * KEY) }

    private fun step(one: String) {
        if (one.length == 1) return letter(one)
        if (one[0] == '=') return correct(one.drop(1))
        if (one[0] != '-') key(one.removePrefix("+"), true)
        if (one[0] != '+') key(one.removePrefix("-"), false)
    }

    private fun letter(letter: String) {
        word += if (large) letter.uppercase() else letter
        large = held and KeyEvent.META_SHIFT_ON != 0
        currentInputConnection?.setComposingText(word, 1)
    }

    private fun correct(to: String) {
        word = ""
        currentInputConnection?.commitText(to, 1)
    }

    private fun key(name: String, down: Boolean) {
        val code = KeyEvent.keyCodeFromString("KEYCODE_$name")
        val bit = when (code) {
            KeyEvent.KEYCODE_SHIFT_LEFT -> KeyEvent.META_SHIFT_ON
            KeyEvent.KEYCODE_CTRL_LEFT -> KeyEvent.META_CTRL_ON
            else -> 0
        }
        // As with a real one, what lets go of Ctrl does not have it any more.
        held = if (down) held or bit else held and bit.inv()
        if (down && bit == KeyEvent.META_SHIFT_ON) large = true
        if (bit == 0 && word.isNotEmpty()) correct(word)
        val now = SystemClock.uptimeMillis()
        currentInputConnection?.sendKeyEvent(KeyEvent(now, now, if (down) KeyEvent.ACTION_DOWN else KeyEvent.ACTION_UP, code, 0, held))
    }

    companion object {
        private var shown: PretendKeyboard? = null
        private var ready = false

        /** Came before the keyboard. */
        private var waits: String? = null

        fun write(what: String) = shown?.takeIf { ready }?.write(what) ?: run { waits = what }
    }
}
