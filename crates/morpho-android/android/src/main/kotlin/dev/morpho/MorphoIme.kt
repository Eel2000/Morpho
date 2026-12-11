package dev.morpho

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Bundle
import android.text.TextUtils
import android.view.KeyEvent
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager

/**
 * The keyboard bridge (docs/text-ime.md §8). Rust's editor is the only copy of
 * the text: the input connection turns every keyboard call into an editor
 * command over JNI and answers queries from the editor's state.
 *
 * Rust asks for keyboard changes through [request], always from a frame
 * callback, never while Kotlin is inside a call into Rust.
 */
internal object MorphoIme {
    // Requests from Rust (`ImeRequest`).
    private const val SHOW = 0
    private const val HIDE = 1
    private const val RESTART = 2
    private const val UPDATE = 3
    private const val PASTE_CLIP = 4

    // Editor commands sent to Rust (`nativeImeEdit`).
    const val COMMIT = 0
    const val COMPOSE = 1
    const val COMPOSING_REGION = 2
    const val FINISH_COMPOSING = 3
    const val DELETE_SURROUNDING = 4
    const val DELETE_SURROUNDING_CODE_POINTS = 5
    const val SET_SELECTION = 6
    const val KEY = 7
    const val ACTION = 8
    const val BEGIN_BATCH = 9
    const val END_BATCH = 10
    const val SELECT_ALL = 11
    const val CUT = 12
    const val PASTE = 13

    /** Paste from Morpho's edit menu (the keyboard did not type it). */
    const val MENU_PASTE = 14

    /** Whether the clipboard holds text, in `a`; no session. */
    const val CLIPBOARD = 15

    /** The surface view that holds the keyboard connection. */
    var view: MorphoSurfaceView? = null

    /** The keyboard session of the focused field, or -1. */
    var session: Long = -1
        private set
    var inputType: Int = 0
        private set
    var imeOptions: Int = 0
        private set

    /** The open connection, for extracted-text updates. */
    var connection: MorphoInputConnection? = null

    /**
     * A key press for [session], from the keyboard or from a hardware keyboard.
     * Returns false for keys a text field doesn't use (Back, volume), so the
     * system still handles them.
     */
    fun key(
        session: Long,
        event: KeyEvent,
    ): Boolean {
        val special =
            when (event.keyCode) {
                KeyEvent.KEYCODE_DEL, KeyEvent.KEYCODE_FORWARD_DEL, KeyEvent.KEYCODE_ENTER,
                KeyEvent.KEYCODE_NUMPAD_ENTER, KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT,
                KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_MOVE_HOME,
                KeyEvent.KEYCODE_MOVE_END,
                -> true

                // Select all, copy, cut, paste, undo, redo.
                KeyEvent.KEYCODE_A, KeyEvent.KEYCODE_C, KeyEvent.KEYCODE_X, KeyEvent.KEYCODE_V,
                KeyEvent.KEYCODE_Z, KeyEvent.KEYCODE_Y,
                -> event.isCtrlPressed

                else -> false
            }
        val char = event.unicodeChar
        when {
            special -> {
                MorphoNative.nativeImeEdit(session, KEY, null, event.keyCode, event.metaState)
            }

            char != 0 && !event.isCtrlPressed -> {
                MorphoNative.nativeImeEdit(session, COMMIT, String(Character.toChars(char)), 1, 0)
            }

            else -> {
                return false
            }
        }
        return true
    }

    private var watching: ClipboardManager? = null

    private fun clipboard(view: MorphoSurfaceView): ClipboardManager =
        view.context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager

    /**
     * Tells Rust whether the clipboard holds text, so the edit menu offers
     * Paste, now and whenever it changes. Reading the description does not
     * count as reading the clipboard (no "pasted" toast).
     */
    private fun watchClipboard(view: MorphoSurfaceView) {
        val clipboard = clipboard(view)
        val report = {
            val has =
                clipboard.hasPrimaryClip() &&
                    clipboard.primaryClipDescription?.let {
                        it.hasMimeType("text/*") || it.hasMimeType("text/html")
                    } == true
            MorphoNative.nativeImeEdit(0, CLIPBOARD, null, if (has) 1 else 0, 0)
        }
        if (watching !== clipboard) {
            watching = clipboard
            clipboard.addPrimaryClipChangedListener { report() }
        }
        report()
    }

    /** Called by Rust: Copy or Cut from the edit menu. */
    @JvmStatic
    fun clip(text: String) {
        val view = view ?: return
        clipboard(view).setPrimaryClip(ClipData.newPlainText(null, text))
    }

    private fun imm(view: MorphoSurfaceView): InputMethodManager =
        view.context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager

    /**
     * Called by Rust. [a] to [d] depend on [kind]: input type and IME options
     * for SHOW; selection start and end, composing start and end (-1 if none)
     * for UPDATE, in UTF-16 units.
     */
    @JvmStatic
    fun request(
        kind: Int,
        session: Long,
        a: Int,
        b: Int,
        c: Int,
        d: Int,
    ) {
        val view = view ?: return
        val imm = imm(view)
        when (kind) {
            SHOW -> {
                val changed = session != this.session
                this.session = session
                inputType = a
                imeOptions = b
                if (!view.hasFocus()) view.requestFocus()
                if (changed) imm.restartInput(view)
                imm.showSoftInput(view, 0)
                watchClipboard(view)
            }

            HIDE -> {
                this.session = -1
                connection = null
                imm.hideSoftInputFromWindow(view.windowToken, 0)
                imm.restartInput(view)
            }

            RESTART -> {
                if (session == this.session) imm.restartInput(view)
            }

            UPDATE -> {
                if (session == this.session) {
                    imm.updateSelection(view, minOf(a, b), maxOf(a, b), c, d)
                    connection?.sendExtractedText(imm)
                }
            }

            PASTE_CLIP -> {
                if (session == this.session) {
                    val clip = clipboard(view).primaryClip
                    if (clip != null && clip.itemCount > 0) {
                        val text = clip.getItemAt(0).coerceToText(view.context).toString()
                        MorphoNative.nativeImeEdit(session, MENU_PASTE, text, 0, 0)
                    }
                }
            }
        }
    }
}

/**
 * One keyboard session's connection. Every method runs on the main thread;
 * positions and counts are UTF-16 units, converted by Rust.
 */
internal class MorphoInputConnection(
    private val view: MorphoSurfaceView,
    private val session: Long,
) : BaseInputConnection(view, false) {
    /** Set when the keyboard asked to monitor extracted text (Samsung Keyboard). */
    private var extractToken: Int = -1

    private fun edit(
        op: Int,
        text: CharSequence? = null,
        a: Int = 0,
        b: Int = 0,
    ): Boolean {
        MorphoNative.nativeImeEdit(session, op, text?.toString(), a, b)
        // Returning false would make some keyboards stop the session.
        return true
    }

    private fun text(): String = MorphoNative.nativeImeText(session) ?: ""

    /** Selection start and end, composing start and end (-1 if none). */
    private fun state(): IntArray = MorphoNative.nativeImeState(session) ?: intArrayOf(0, 0, -1, -1)

    override fun commitText(
        text: CharSequence?,
        newCursorPosition: Int,
    ) = edit(MorphoIme.COMMIT, text ?: "", newCursorPosition)

    override fun setComposingText(
        text: CharSequence?,
        newCursorPosition: Int,
    ) = edit(MorphoIme.COMPOSE, text ?: "", newCursorPosition)

    override fun setComposingRegion(
        start: Int,
        end: Int,
    ) = edit(MorphoIme.COMPOSING_REGION, null, start, end)

    override fun finishComposingText() = edit(MorphoIme.FINISH_COMPOSING)

    override fun deleteSurroundingText(
        beforeLength: Int,
        afterLength: Int,
    ) = edit(MorphoIme.DELETE_SURROUNDING, null, beforeLength, afterLength)

    override fun deleteSurroundingTextInCodePoints(
        beforeLength: Int,
        afterLength: Int,
    ) = edit(MorphoIme.DELETE_SURROUNDING_CODE_POINTS, null, beforeLength, afterLength)

    override fun setSelection(
        start: Int,
        end: Int,
    ) = edit(MorphoIme.SET_SELECTION, null, start, end)

    override fun beginBatchEdit() = edit(MorphoIme.BEGIN_BATCH)

    override fun endBatchEdit(): Boolean {
        edit(MorphoIme.END_BATCH)
        return false // no batch is open any more
    }

    override fun performEditorAction(actionCode: Int) = edit(MorphoIme.ACTION)

    override fun sendKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) MorphoIme.key(session, event)
        return true
    }

    override fun performContextMenuAction(id: Int): Boolean {
        val clipboard = view.context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        when (id) {
            android.R.id.selectAll -> {
                edit(MorphoIme.SELECT_ALL)
            }

            android.R.id.copy, android.R.id.cut -> {
                val selected = getSelectedText(0)
                if (!selected.isNullOrEmpty()) {
                    clipboard.setPrimaryClip(ClipData.newPlainText(null, selected))
                    if (id == android.R.id.cut) edit(MorphoIme.CUT)
                }
            }

            android.R.id.paste, android.R.id.pasteAsPlainText -> {
                val clip = clipboard.primaryClip
                if (clip != null && clip.itemCount > 0) {
                    edit(MorphoIme.PASTE, clip.getItemAt(0).coerceToText(view.context))
                }
            }

            else -> {
                return false
            }
        }
        return true
    }

    override fun getTextBeforeCursor(
        n: Int,
        flags: Int,
    ): CharSequence {
        val text = text()
        val start = minOf(state()[0], state()[1]).coerceIn(0, text.length)
        return text.substring(maxOf(0, start - n), start)
    }

    override fun getTextAfterCursor(
        n: Int,
        flags: Int,
    ): CharSequence {
        val text = text()
        val end = maxOf(state()[0], state()[1]).coerceIn(0, text.length)
        return text.substring(end, minOf(text.length, end + n))
    }

    override fun getSelectedText(flags: Int): CharSequence? {
        val text = text()
        val s = state()
        val start = minOf(s[0], s[1]).coerceIn(0, text.length)
        val end = maxOf(s[0], s[1]).coerceIn(0, text.length)
        return if (start == end) null else text.substring(start, end)
    }

    override fun getCursorCapsMode(reqModes: Int): Int {
        val text = text()
        val start = minOf(state()[0], state()[1]).coerceIn(0, text.length)
        return TextUtils.getCapsMode(text, start, reqModes)
    }

    /** Complete, not a stub: Samsung Keyboard relies on it (text-ime.md §8). */
    override fun getExtractedText(
        request: ExtractedTextRequest?,
        flags: Int,
    ): ExtractedText {
        if (flags and InputConnection.GET_EXTRACTED_TEXT_MONITOR != 0) {
            extractToken = request?.token ?: 0
        }
        return extracted()
    }

    private fun extracted(): ExtractedText {
        val s = state()
        return ExtractedText().apply {
            text = this@MorphoInputConnection.text()
            startOffset = 0
            partialStartOffset = -1
            partialEndOffset = -1
            selectionStart = s[0]
            selectionEnd = s[1]
            flags =
                if (MorphoIme.inputType and EditorInfo.TYPE_TEXT_FLAG_MULTI_LINE == 0) {
                    ExtractedText.FLAG_SINGLE_LINE
                } else {
                    0
                }
        }
    }

    /** Tells a monitoring keyboard about a change. */
    fun sendExtractedText(imm: InputMethodManager) {
        if (extractToken >= 0) imm.updateExtractedText(view, extractToken, extracted())
    }

    override fun requestCursorUpdates(cursorUpdateMode: Int) = false

    override fun performPrivateCommand(
        action: String?,
        data: Bundle?,
    ) = false

    override fun closeConnection() {
        if (MorphoIme.connection === this) MorphoIme.connection = null
        super.closeConnection()
    }
}
