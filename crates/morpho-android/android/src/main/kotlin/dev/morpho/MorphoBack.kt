package dev.morpho

import java.lang.ref.WeakReference

/**
 * Rust says, after a frame, whether back would close something in the app
 * (a pushed screen, a sheet, a dialog, the edit menu). The activity takes
 * back only then, so leaving the app keeps the system's predictive-back
 * animation (docs/app-basics.md §5).
 */
internal object MorphoBack {
    private var activity: WeakReference<MorphoActivity>? = null

    fun attach(activity: MorphoActivity) {
        this.activity = WeakReference(activity)
    }

    @JvmStatic
    fun setWanted(wanted: Boolean) {
        activity?.get()?.setBackWanted(wanted)
    }
}
