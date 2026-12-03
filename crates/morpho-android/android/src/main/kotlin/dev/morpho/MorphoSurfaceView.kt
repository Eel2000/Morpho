package dev.morpho

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.WindowInsets

/**
 * The surface Rust draws into, and the source of touches (docs/hosts.md §4).
 * Surface callbacks and touches go straight to Rust; Rust schedules frames
 * itself with the NDK choreographer.
 */
@SuppressLint("ViewConstructor")
internal class MorphoSurfaceView(context: Context) : SurfaceView(context), SurfaceHolder.Callback {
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

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        MorphoNative.nativeSurfaceChanged(holder.surface)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        // Rust releases the window before returning, as Android requires.
        MorphoNative.nativeSurfaceDestroyed()
    }

    @SuppressLint("ClickableViewAccessibility") // taps are hit-tested in Rust
    override fun onTouchEvent(event: MotionEvent): Boolean {
        MorphoNative.nativeTouch(event.actionMasked, event.x, event.y)
        return true
    }
}
