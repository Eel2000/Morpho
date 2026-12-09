package dev.morpho

import android.app.Activity
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.view.View
import android.view.WindowInsetsController
import android.view.WindowManager
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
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

        val rust = MorphoNative.nativeCreate(applicationContext, resources.displayMetrics.density)
        check(rust == MorphoNative.PROTOCOL_VERSION) {
            "Morpho version mismatch: Kotlin host speaks protocol " +
                "${MorphoNative.PROTOCOL_VERSION}, the Rust library speaks $rust. " +
                "Rebuild the app (a stale Gradle cache is the usual cause)."
        }
        MorphoBack.attach(this)
        setContentView(MorphoSurfaceView(this))
        drawEdgeToEdge()
    }

    /**
     * Draws under the status bar, navigation bar and cutouts on every Android
     * version, as Android 15+ requires anyway (docs/hosts.md §5). The surface
     * reports the covered area as insets; Rust keeps content inside it.
     */
    @Suppress("DEPRECATION") // the pre-API 30 flags and bar colours
    private fun drawEdgeToEdge() {
        val w = window
        w.statusBarColor = Color.TRANSPARENT
        w.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= 29) {
            w.isStatusBarContrastEnforced = false
            w.isNavigationBarContrastEnforced = false
        }
        if (Build.VERSION.SDK_INT >= 28) {
            w.attributes = w.attributes.apply {
                layoutInDisplayCutoutMode = if (Build.VERSION.SDK_INT >= 30) {
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                } else {
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                }
            }
        }
        // Dark bar icons: app content is light until theming lands.
        if (Build.VERSION.SDK_INT >= 30) {
            w.setDecorFitsSystemWindows(false)
            val light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            w.insetsController?.setSystemBarsAppearance(light, light)
        } else {
            w.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
                View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION or
                View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or
                View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
        }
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

    /** The callback registered while Rust has something to close (API 33+). */
    private var backCallback: Any? = null

    /**
     * Rust has something to close, or no longer has (after a frame). On
     * API 33+ an `OnBackInvokedCallback` takes back only while it does: on
     * Android 16, apps targeting API 36 never get [onBackPressed], and
     * leaving the app keeps the system's predictive-back animation
     * (docs/app-basics.md §5).
     */
    internal fun setBackWanted(wanted: Boolean) {
        if (Build.VERSION.SDK_INT < 33 || wanted == (backCallback != null)) return
        val dispatcher = onBackInvokedDispatcher
        if (wanted) {
            val callback = OnBackInvokedCallback {
                if (!MorphoNative.nativeBack()) systemBack()
            }
            dispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                callback,
            )
            backCallback = callback
        } else {
            dispatcher.unregisterOnBackInvokedCallback(backCallback as OnBackInvokedCallback)
            backCallback = null
        }
    }

    /** The system's own back: what happens when Morpho closed nothing. */
    private fun systemBack() {
        if (Build.VERSION.SDK_INT >= 33) {
            (backCallback as? OnBackInvokedCallback)?.let {
                onBackInvokedDispatcher.unregisterOnBackInvokedCallback(it)
            }
            backCallback = null
        }
        @Suppress("DEPRECATION")
        super.onBackPressed()
    }

    /**
     * Back below API 33 (and wherever the system still calls this): Rust
     * first, which pops a screen or closes a sheet, a dialog or the edit
     * menu; otherwise the system handles it (closing the app).
     */
    @Deprecated("Called below API 33; OnBackInvokedCallback takes back above")
    override fun onBackPressed() {
        if (!MorphoNative.nativeBack()) {
            @Suppress("DEPRECATION")
            super.onBackPressed()
        }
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
