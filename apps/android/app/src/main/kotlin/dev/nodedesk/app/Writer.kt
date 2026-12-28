package dev.nodedesk.app

import android.os.Build
import android.provider.Settings
import android.text.InputType
import android.text.Selection
import android.text.SpannableStringBuilder
import android.text.TextUtils
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale

/** Ctrl, Win or the left Alt is down. The right Alt only chooses the third character of a key. */
val KeyEvent.shortcut get() = isCtrlPressed || isMetaPressed || metaState and KeyEvent.META_ALT_LEFT_ON != 0

/** Chinese or Japanese is written in steps. A keyboard that does not say its language has the one of the phone. */
fun writesInSteps(tag: String, locale: String, phone: String) =
    tag.ifEmpty { locale }.ifEmpty { phone }.split('-', '_').first().lowercase() in setOf("zh", "ja", "yue")

/**
 * The text field that the phone's keyboard writes into. It remembers the text,
 * because a keyboard corrects words after they are written, and passes every
 * change on to the PC.
 */
class Writer(private val view: View, private val keys: ExtraKeys, private val real: RealKeys) {
    private val text = SpannableStringBuilder().also { Selection.setSelection(it, 0) }
    private val typing = Typing()
    private val keyboard = view.context.getSystemService(InputMethodManager::class.java)

    /** Letters that will become Chinese or Japanese characters. The PC does not have them yet. */
    var unfinished by mutableStateOf("")
        private set

    /** The keyboard that writes here. Each one is an app of its own. */
    private var writes = ""
    private val chosen get() = Settings.Secure.getString(view.context.contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD).orEmpty()

    /** The person changes to another keyboard. */
    val changing get() = writes != chosen

    fun connect(info: EditorInfo): InputConnection {
        writes = chosen
        info.inputType = InputType.TYPE_CLASS_TEXT
        // The text may be a password on the PC, so the keyboard must not learn it.
        info.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING or
            EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN
        info.initialSelStart = Selection.getSelectionStart(text)
        info.initialSelEnd = Selection.getSelectionEnd(text)
        if (Build.VERSION.SDK_INT >= 30) info.setInitialSurroundingText(text)
        return Connection()
    }

    /** A key has moved the cursor on the PC or changed what stands there. */
    private var outdated = false

    /** Keys that only change others, such as Shift, do not count here. */
    fun pressed() {
        outdated = true
        settle()
    }

    /**
     * Forgets as soon as no key is down any more. Forgetting starts the keyboard again. In the middle of a key it would
     * never say that this key came up, and after its own Shift it would write a small letter.
     */
    fun settle() {
        if (outdated && !real.busy) forget()
    }

    /** The next text goes to another place on the PC. Letters written while the keyboard starts again are lost. */
    fun forget() {
        outdated = false
        typing.forget()
        unfinished = ""
        if (text.isEmpty()) return
        text.clear()
        keyboard.restartInput(view)
    }

    private fun follow() {
        var now = text.toString()
        var cursor = Selection.getSelectionEnd(text)
        val from = BaseInputConnection.getComposingSpanStart(text)
        val to = BaseInputConnection.getComposingSpanEnd(text)
        unfinished = ""
        if (from in 0 until to && writesInSteps()) {
            unfinished = now.substring(from, to)
            now = now.removeRange(from, to)
            cursor = if (cursor < to) minOf(cursor, from) else cursor - (to - from)
        }
        val shortcut = keys.shortcut
        keys.write(typing.follow(now, cursor))
        // The PC did not write this letter, so the next word must not begin with it.
        if (shortcut && !keys.shortcut) return forget()
        keyboard.updateSelection(
            view, Selection.getSelectionStart(text), Selection.getSelectionEnd(text),
            BaseInputConnection.getComposingSpanStart(text), BaseInputConnection.getComposingSpanEnd(text),
        )
    }

    @Suppress("DEPRECATION") // Older keyboards say their language only there.
    private fun writesInSteps() = keyboard.currentInputMethodSubtype.let {
        writesInSteps(it?.languageTag.orEmpty(), it?.locale.orEmpty(), Locale.getDefault().language)
    }

    /** Keys of the phone's keyboard that are no text and are down. */
    private val passed = mutableSetOf<Int>()

    private fun pass(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) passed += event.keyCode else passed -= event.keyCode
        return view.dispatchKeyEvent(event)
    }

    /** The phone's keyboard starts again or closes. It does not always say then that its keys came up. */
    fun letGo() {
        real.shift = false
        for (key in passed) real.lift(key)?.let(keys::write)
        passed.clear()
    }

    private inner class Connection : BaseInputConnection(view, true) {
        private var changes = 0

        override fun getEditable() = text

        override fun beginBatchEdit(): Boolean {
            changes++
            return true
        }

        override fun endBatchEdit(): Boolean {
            if (changes > 0 && --changes == 0) follow()
            return changes > 0
        }

        private fun change(work: () -> Boolean): Boolean {
            beginBatchEdit()
            return work().also { endBatchEdit() }
        }

        override fun setSelection(start: Int, end: Int) = change { super.setSelection(start, end) }
        override fun finishComposingText() = change { super.finishComposingText() }

        override fun deleteSurroundingText(before: Int, after: Int): Boolean {
            deleteBeyond(before, after)
            return super.deleteSurroundingText(before, after)
        }

        override fun deleteSurroundingTextInCodePoints(before: Int, after: Int): Boolean {
            deleteBeyond(before, after)
            return super.deleteSurroundingTextInCodePoints(before, after)
        }

        /** This field ends at the cursor, but the one on the PC may go on. */
        private fun deleteBeyond(before: Int, after: Int) {
            if (before > 0 && Selection.getSelectionEnd(text) == 0) keys.press(Vk.BACKSPACE)
            else if (after > 0 && Selection.getSelectionStart(text) == text.length) keys.press(Vk.DELETE)
        }

        override fun sendKeyEvent(event: KeyEvent): Boolean {
            val down = event.action == KeyEvent.ACTION_DOWN
            val character = event.unicodeChar
            when {
                event.keyCode == KeyEvent.KEYCODE_SHIFT_LEFT || event.keyCode == KeyEvent.KEYCODE_SHIFT_RIGHT -> {
                    real.shift = down
                    settle()
                }
                // Some keyboards have Ctrl. Ctrl and Backspace take a whole word, and this text does not know which.
                !down || event.shortcut -> return pass(event)
                event.keyCode == KeyEvent.KEYCODE_DEL -> delete()
                event.keyCode == KeyEvent.KEYCODE_ENTER -> commitText("\n", 1)
                character < ' '.code -> return pass(event)
                else -> commitText(String(Character.toChars(character)), 1)
            }
            return true
        }

        private fun delete() {
            val end = Selection.getSelectionEnd(text)
            val start = Selection.getSelectionStart(text)
            val from = if (start == end) TextUtils.getOffsetBefore(text, end) else minOf(start, end)
            if (from == maxOf(start, end)) return keys.press(Vk.BACKSPACE)
            change { text.delete(from, maxOf(start, end)).isNotEmpty() }
        }

        override fun performEditorAction(action: Int) = commitText("\n", 1)

        override fun performContextMenuAction(id: Int): Boolean {
            val key = when (id) {
                android.R.id.selectAll -> 'A'
                android.R.id.cut -> 'X'
                android.R.id.copy -> 'C'
                android.R.id.paste, android.R.id.pasteAsPlainText -> 'V'
                android.R.id.undo -> 'Z'
                android.R.id.redo -> 'Y'
                else -> return false
            }
            forget()
            keys.together(Vk.CTRL, key.code)
            return true
        }

        override fun getExtractedText(request: ExtractedTextRequest?, flags: Int) = ExtractedText().also {
            it.text = text
            it.selectionStart = Selection.getSelectionStart(text)
            it.selectionEnd = Selection.getSelectionEnd(text)
        }
    }
}
