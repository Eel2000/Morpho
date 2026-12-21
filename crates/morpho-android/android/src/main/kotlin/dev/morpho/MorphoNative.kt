package dev.morpho

import android.content.Context
import android.view.Surface

/**
 * The JNI bridge. Every function runs on the main thread; Rust implements them
 * (generated in the app's library by `morpho_android::main!`).
 *
 * Calls go from Kotlin to Rust. Rust queues work and answers through the
 * NDK (window, choreographer); the one call back, [MorphoIme.request], is made
 * from a frame callback, never while Kotlin is inside a call into Rust.
 */
internal object MorphoNative {
    /**
     * Bumped whenever these signatures or their meaning change. Kotlin and Rust
     * must agree; a stale build stops with a clear message instead of a JNI crash.
     */
    const val PROTOCOL_VERSION = 13

    /**
     * Creates the app. [context] is the application context, which Rust hands
     * to crates that call Android APIs (ndk-context). Returns Rust's protocol
     * version.
     */
    @JvmStatic external fun nativeCreate(
        context: Context,
        density: Float,
    ): Int

    @JvmStatic external fun nativeSurfaceChanged(surface: Surface)

    @JvmStatic external fun nativeSurfaceDestroyed()

    /** [action] is a `MotionEvent` masked action; x and y are in pixels. */
    @JvmStatic external fun nativeTouch(
        action: Int,
        x: Float,
        y: Float,
    )

    @JvmStatic external fun nativeDensity(density: Float)

    /** The system bars and display cutouts over the surface, in pixels. */
    @JvmStatic external fun nativeInsets(
        left: Int,
        top: Int,
        right: Int,
        bottom: Int,
    )

    /**
     * Light or dark, and on Android 12+ the wallpaper's palettes: 65 colours,
     * 13 shades each of `system_accent1`, `accent2`, `accent3`, `neutral1` and
     * `neutral2` (null before Android 12), and the font scale the user chose.
     */
    @JvmStatic external fun nativeAppearance(
        dark: Boolean,
        palettes: IntArray?,
        fontScale: Float,
        reduceMotion: Boolean,
    )

    /**
     * How the user writes dates and times: one field per line, lists separated
     * by tabs, in the order of `morpho_core::env::Locale`. [utcOffset] is how
     * far local time is ahead of UTC, in seconds.
     */
    @JvmStatic external fun nativeLocale(
        locale: String,
        utcOffset: Int,
    )

    /** See [Lifecycle]. */
    @JvmStatic external fun nativeLifecycle(state: Int)

    @JvmStatic external fun nativeDestroy()

    /**
     * Back was pressed or swiped. True if Morpho closed something (a sheet, a
     * dialog, the edit menu); false to let the system handle it.
     */
    @JvmStatic external fun nativeBack(): Boolean

    /** The height of the keyboard over the bottom of the surface, in pixels. */
    @JvmStatic external fun nativeKeyboardInset(bottom: Int)

    /**
     * The focused field for a new input connection: input type, IME options,
     * selection start and end (UTF-16), or null when no field has focus.
     */
    @JvmStatic external fun nativeImeConfig(session: Long): IntArray?

    /** The focused field's text, or null if [session] ended. */
    @JvmStatic external fun nativeImeText(session: Long): String?

    /** Selection start and end, composing start and end (-1 if none), UTF-16. */
    @JvmStatic external fun nativeImeState(session: Long): IntArray?

    /**
     * Kotlin's answer to Rust's call [id]: numbers (see [MorphoPlatform.result])
     * or a text ([MorphoPlatform.textResult]).
     */
    @JvmStatic external fun nativeCallback(
        id: Long,
        code: Int,
        data: IntArray?,
        text: String?,
    )

    /** A screen reader turned on or off: Rust reports its nodes only while one is on. */
    @JvmStatic external fun nativeAccessibilityEnabled(enabled: Boolean)

    /**
     * What TalkBack reads, one node per line (see `morpho_core::accessibility::encode`),
     * bounds in view pixels; null before the first frame.
     */
    @JvmStatic external fun nativeAccessibilityNodes(): String?

    /** TalkBack's action on node [id]: 0 is a double tap. True if it did something. */
    @JvmStatic external fun nativeAccessibilityAction(
        id: Long,
        action: Int,
    ): Boolean

    /** One editor command, see [MorphoIme]. False if [session] ended. */
    @JvmStatic external fun nativeImeEdit(
        session: Long,
        op: Int,
        text: String?,
        a: Int,
        b: Int,
    ): Boolean
}

/** Lifecycle states sent to Rust (docs/hosts.md §6). */
internal object Lifecycle {
    const val RESUMED = 0
    const val INACTIVE = 1
    const val BACKGROUND = 2
    const val TERMINATING = 3
}
