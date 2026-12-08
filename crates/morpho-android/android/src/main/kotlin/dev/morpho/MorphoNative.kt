package dev.morpho

import android.content.Context
import android.view.Surface

/**
 * The JNI bridge. Every function runs on the main thread; Rust implements them
 * (generated in the app's library by `morpho_android::main!`).
 *
 * Calls only go from Kotlin to Rust. Rust queues work and answers through the
 * NDK (window, choreographer), so Rust never calls back into Kotlin mid-call.
 */
internal object MorphoNative {
    /**
     * Bumped whenever these signatures or their meaning change. Kotlin and Rust
     * must agree; a stale build stops with a clear message instead of a JNI crash.
     */
    const val PROTOCOL_VERSION = 3

    /**
     * Creates the app. [context] is the application context, which Rust hands
     * to crates that call Android APIs (ndk-context). Returns Rust's protocol
     * version.
     */
    @JvmStatic external fun nativeCreate(context: Context, density: Float): Int

    @JvmStatic external fun nativeSurfaceChanged(surface: Surface)

    @JvmStatic external fun nativeSurfaceDestroyed()

    /** [action] is a `MotionEvent` masked action; x and y are in pixels. */
    @JvmStatic external fun nativeTouch(action: Int, x: Float, y: Float)

    @JvmStatic external fun nativeDensity(density: Float)

    /** The system bars and display cutouts over the surface, in pixels. */
    @JvmStatic external fun nativeInsets(left: Int, top: Int, right: Int, bottom: Int)

    /** See [Lifecycle]. */
    @JvmStatic external fun nativeLifecycle(state: Int)

    @JvmStatic external fun nativeDestroy()
}

/** Lifecycle states sent to Rust (docs/hosts.md §6). */
internal object Lifecycle {
    const val RESUMED = 0
    const val INACTIVE = 1
    const val BACKGROUND = 2
    const val TERMINATING = 3
}
