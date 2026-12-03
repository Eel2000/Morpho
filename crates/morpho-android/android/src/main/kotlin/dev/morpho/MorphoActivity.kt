package dev.morpho

import android.app.Activity
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Bundle
import android.util.Log
import java.io.File

/**
 * The activity every Morpho app uses (docs/hosts.md §3). It loads the app's Rust
 * library, creates the app, and shows a [MorphoSurfaceView]. Configuration
 * changes are declared in the app manifest, so rotation and dark mode do not
 * recreate the activity and Rust state survives them.
 *
 * The library name comes from the manifest:
 * `<meta-data android:name="dev.morpho.lib_name" android:value="counter" />`
 * loads `libcounter.so`.
 */
open class MorphoActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        loadRustLibrary(libraryName())

        val rust = MorphoNative.nativeCreate(resources.displayMetrics.density)
        check(rust == MorphoNative.PROTOCOL_VERSION) {
            "Morpho version mismatch: Kotlin host speaks protocol " +
                "${MorphoNative.PROTOCOL_VERSION}, the Rust library speaks $rust. " +
                "Rebuild the app (a stale Gradle cache is the usual cause)."
        }
        setContentView(MorphoSurfaceView(this))
    }

    /**
     * Loads `lib<name>.so` from the APK, or, in a debuggable app, the copy that
     * `cargo xtask android run` hot-swapped into `files/morpho/` if it is newer
     * than the installed APK. Release builds never look there.
     */
    private fun loadRustLibrary(name: String) {
        val debuggable = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        if (debuggable) {
            val override = File(File(filesDir, "morpho"), "lib$name.so")
            val installed = packageManager.getPackageInfo(packageName, 0).lastUpdateTime
            if (override.isFile && override.lastModified() > installed) {
                Log.i(TAG, "Loading hot-swapped ${override.path}")
                System.load(override.path)
                return
            }
        }
        System.loadLibrary(name)
    }

    private fun libraryName(): String {
        val info = packageManager.getActivityInfo(componentName, PackageManager.GET_META_DATA)
        return info.metaData?.getString(LIB_NAME)
            ?: applicationInfo.metaData?.getString(LIB_NAME)
            ?: error("Add <meta-data android:name=\"$LIB_NAME\" android:value=\"<rust library>\" /> to the manifest")
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        MorphoNative.nativeDensity(resources.displayMetrics.density)
    }

    override fun onResume() {
        super.onResume()
        MorphoNative.nativeLifecycle(Lifecycle.RESUMED)
    }

    override fun onPause() {
        MorphoNative.nativeLifecycle(Lifecycle.INACTIVE)
        super.onPause()
    }

    override fun onStop() {
        MorphoNative.nativeLifecycle(Lifecycle.BACKGROUND)
        super.onStop()
    }

    override fun onDestroy() {
        if (isFinishing) {
            MorphoNative.nativeLifecycle(Lifecycle.TERMINATING)
        }
        MorphoNative.nativeDestroy()
        super.onDestroy()
    }

    private companion object {
        const val LIB_NAME = "dev.morpho.lib_name"
        const val TAG = "Morpho"
    }
}
