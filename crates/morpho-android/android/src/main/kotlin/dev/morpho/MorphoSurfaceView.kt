package dev.morpho

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.WindowInsets
import android.view.accessibility.AccessibilityNodeProvider
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection

/**
 * The surface Rust draws into, and the source of touches (docs/hosts.md §4).
 * Surface callbacks and touches go straight to Rust; Rust schedules frames
 * itself with the NDK choreographer.
 */
@SuppressLint("ViewConstructor")
internal class MorphoSurfaceView(
    context: Context,
) : SurfaceView(context),
    SurfaceHolder.Callback {
    init {
        holder.addCallback(this)
        isFocusable = true
        isFocusableInTouchMode = true
        setOnApplyWindowInsetsListener { _, insets ->
            sendInsets(insets)
            insets
        }
    }

    /** System bars and cutouts, so Rust can keep content clear of them. */
    @Suppress("DEPRECATION") // the systemWindowInset* fields before API 30
    private fun sendInsets(insets: WindowInsets) {
        if (Build.VERSION.SDK_INT >= 30) {
            val i = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            MorphoNative.nativeInsets(i.left, i.top, i.right, i.bottom)
            MorphoNative.nativeKeyboardInset(insets.getInsets(WindowInsets.Type.ime()).bottom)
            return
        }
        var left = insets.systemWindowInsetLeft
        var top = insets.systemWindowInsetTop
        var right = insets.systemWindowInsetRight
        var bottom = insets.systemWindowInsetBottom
        if (Build.VERSION.SDK_INT >= 28) {
            insets.displayCutout?.let {
                left = maxOf(left, it.safeInsetLeft)
                top = maxOf(top, it.safeInsetTop)
                right = maxOf(right, it.safeInsetRight)
                bottom = maxOf(bottom, it.safeInsetBottom)
            }
        }
        MorphoNative.nativeInsets(left, top, right, bottom)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        // Size and format arrive in surfaceChanged, which always follows.
    }

    override fun surfaceChanged(
        holder: SurfaceHolder,
        format: Int,
        width: Int,
        height: Int,
    ) {
        MorphoNative.nativeSurfaceChanged(holder.surface)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        // Rust releases the window before returning, as Android requires.
        MorphoNative.nativeSurfaceDestroyed()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        MorphoIme.view = this
        MorphoAccessibility.attach(this)
    }

    /** TalkBack's view of what Rust draws: one virtual child per node. */
    override fun getAccessibilityNodeProvider(): AccessibilityNodeProvider = MorphoAccessibility.provider

    /** Touch exploration: TalkBack reads what is under the finger. */
    override fun dispatchHoverEvent(event: MotionEvent): Boolean = MorphoAccessibility.hover(event) || super.dispatchHoverEvent(event)

    override fun onDetachedFromWindow() {
        if (MorphoIme.view === this) MorphoIme.view = null
        super.onDetachedFromWindow()
    }

    /** A Morpho text field has focus: the view takes keyboard input for it. */
    override fun onCheckIsTextEditor(): Boolean = MorphoIme.session >= 0

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? {
        val session = MorphoIme.session
        if (session < 0) return null
        val config = MorphoNative.nativeImeConfig(session) ?: return null
        outAttrs.inputType = config[0]
        outAttrs.imeOptions = config[1]
        outAttrs.initialSelStart = config[2]
        outAttrs.initialSelEnd = config[3]
        return MorphoInputConnection(this, session).also { MorphoIme.connection = it }
    }

    /** Hardware keyboards send key events to the view, not to the connection. */
    override fun onKeyDown(
        keyCode: Int,
        event: KeyEvent,
    ): Boolean {
        val session = MorphoIme.session
        if (session >= 0 && MorphoIme.key(session, event)) return true
        return super.onKeyDown(keyCode, event)
    }

    @SuppressLint("ClickableViewAccessibility") // taps are hit-tested in Rust
    override fun onTouchEvent(event: MotionEvent): Boolean {
        MorphoNative.nativeTouch(event.actionMasked, event.x, event.y)
        return true
    }
}
