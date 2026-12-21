package dev.morpho

import android.app.Activity
import java.lang.ref.WeakReference

/**
 * What Morpho's plugin crates need from the host (docs/polish.md §13): the
 * activity (permission requests and file pickers need one), and a way to
 * answer a call from Rust later ([result], [textResult]).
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
        MorphoNative.nativeCallback(id, code, data, null)
    }

    /** The same, with a text for an answer. Call both on the main thread. */
    fun textResult(
        id: Long,
        code: Int,
        text: String?,
    ) {
        MorphoNative.nativeCallback(id, code, null, text)
    }
}
