package dev.morpho

import android.app.Activity
import java.lang.ref.WeakReference

/**
 * What Morpho's plugin crates need from the host (docs/polish.md §13): the
 * activity (permission requests need one), and a way to answer a call from
 * Rust later ([result]).
 */
internal object MorphoPlatform {
    private var activity: WeakReference<Activity>? = null

    fun attach(activity: Activity) {
        this.activity = WeakReference(activity)
    }

    fun activity(): Activity? = activity?.get()

    /** Answers Rust's call [id]: [code] 0 for success, and some numbers. */
    @JvmStatic
    fun result(
        id: Long,
        code: Int,
        data: IntArray?,
    ) {
        MorphoNative.nativeCallback(id, code, data)
    }
}
