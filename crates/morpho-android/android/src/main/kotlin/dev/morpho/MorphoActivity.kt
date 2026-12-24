package dev.morpho

import android.app.Activity
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.text.format.DateFormat
import android.util.Log
import android.view.View
import android.view.WindowInsetsController
import android.view.WindowManager
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import java.io.File
import java.text.DateFormatSymbols
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.GregorianCalendar
import java.util.TimeZone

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
        MorphoPlatform.attach(this)
        setContentView(MorphoSurfaceView(this))
        drawEdgeToEdge()
        reportAppearance()
    }

    private fun isDark(): Boolean =
        (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES

    /**
     * Tells Rust whether the system is light or dark, with the wallpaper's
     * palettes on Android 12+ (themes with dynamic colour use them), the
     * font scale and "Remove animations", and turns the bar icons to match.
     */
    private fun reportAppearance() {
        val dark = isDark()
        MorphoNative.nativeAppearance(
            dark,
            dynamicPalettes(),
            resources.configuration.fontScale,
            reduceMotion(),
        )
        barIcons(dark)
    }

    /**
     * Tells Rust how the user writes dates and times (names, order, 12- or
     * 24-hour clock) and the time zone: Morpho draws its own date and time
     * pickers and carries no locale data.
     */
    private fun reportLocale() {
        val locale = resources.configuration.locales[0]
        val utc = TimeZone.getTimeZone("UTC")

        fun names(
            pattern: String,
            count: Int,
            step: Int,
        ): String {
            // 1 January 2024 was a Monday: seven days from it are a week,
            // twelve months from it a year.
            val day = GregorianCalendar(utc, locale).apply { set(2024, Calendar.JANUARY, 1, 12, 0) }
            val format = SimpleDateFormat(pattern, locale).apply { calendar = GregorianCalendar(utc, locale) }
            return (0 until count).joinToString("\t") { format.format(day.time).also { _ -> day.add(step, 1) } }
        }

        fun best(skeleton: String): String = DateFormat.getBestDateTimePattern(locale, skeleton)
        val (am, pm) = DateFormatSymbols.getInstance(locale).amPmStrings
        val lines =
            listOf(
                locale.toLanguageTag(),
                names("LLLL", 12, Calendar.MONTH),
                names("MMM", 12, Calendar.MONTH),
                names("EEE", 7, Calendar.DAY_OF_MONTH),
                names("ccccc", 7, Calendar.DAY_OF_MONTH),
                // Calendar counts from Sunday (1), Morpho from Monday (0).
                ((Calendar.getInstance(locale).firstDayOfWeek + 5) % 7).toString(),
                am,
                pm,
                best("yMMMd"),
                best("yMMMM"),
                best("EEEMMMd"),
                best("yMMdd"),
                best(if (DateFormat.is24HourFormat(this)) "Hm" else "hm"),
                getString(android.R.string.ok),
                getString(android.R.string.cancel),
            )
        val offset = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000
        MorphoNative.nativeLocale(lines.joinToString("\n"), offset)
    }

    /** "Remove animations" (Accessibility) sets the animator scale to 0. */
    private fun reduceMotion(): Boolean = Settings.Global.getFloat(contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f

    private fun dynamicPalettes(): IntArray? {
        if (Build.VERSION.SDK_INT < 31) return null
        val ids =
            intArrayOf(
                android.R.color.system_accent1_0,
                android.R.color.system_accent1_10,
                android.R.color.system_accent1_50,
                android.R.color.system_accent1_100,
                android.R.color.system_accent1_200,
                android.R.color.system_accent1_300,
                android.R.color.system_accent1_400,
                android.R.color.system_accent1_500,
                android.R.color.system_accent1_600,
                android.R.color.system_accent1_700,
                android.R.color.system_accent1_800,
                android.R.color.system_accent1_900,
                android.R.color.system_accent1_1000,
                android.R.color.system_accent2_0,
                android.R.color.system_accent2_10,
                android.R.color.system_accent2_50,
                android.R.color.system_accent2_100,
                android.R.color.system_accent2_200,
                android.R.color.system_accent2_300,
                android.R.color.system_accent2_400,
                android.R.color.system_accent2_500,
                android.R.color.system_accent2_600,
                android.R.color.system_accent2_700,
                android.R.color.system_accent2_800,
                android.R.color.system_accent2_900,
                android.R.color.system_accent2_1000,
                android.R.color.system_accent3_0,
                android.R.color.system_accent3_10,
                android.R.color.system_accent3_50,
                android.R.color.system_accent3_100,
                android.R.color.system_accent3_200,
                android.R.color.system_accent3_300,
                android.R.color.system_accent3_400,
                android.R.color.system_accent3_500,
                android.R.color.system_accent3_600,
                android.R.color.system_accent3_700,
                android.R.color.system_accent3_800,
                android.R.color.system_accent3_900,
                android.R.color.system_accent3_1000,
                android.R.color.system_neutral1_0,
                android.R.color.system_neutral1_10,
                android.R.color.system_neutral1_50,
                android.R.color.system_neutral1_100,
                android.R.color.system_neutral1_200,
                android.R.color.system_neutral1_300,
                android.R.color.system_neutral1_400,
                android.R.color.system_neutral1_500,
                android.R.color.system_neutral1_600,
                android.R.color.system_neutral1_700,
                android.R.color.system_neutral1_800,
                android.R.color.system_neutral1_900,
                android.R.color.system_neutral1_1000,
                android.R.color.system_neutral2_0,
                android.R.color.system_neutral2_10,
                android.R.color.system_neutral2_50,
                android.R.color.system_neutral2_100,
                android.R.color.system_neutral2_200,
                android.R.color.system_neutral2_300,
                android.R.color.system_neutral2_400,
                android.R.color.system_neutral2_500,
                android.R.color.system_neutral2_600,
                android.R.color.system_neutral2_700,
                android.R.color.system_neutral2_800,
                android.R.color.system_neutral2_900,
                android.R.color.system_neutral2_1000,
            )
        return IntArray(ids.size) { getColor(ids[it]) }
    }

    /** Dark bar icons on a light app, light ones on a dark app. */
    @Suppress("DEPRECATION") // the pre-API 30 flags
    private fun barIcons(dark: Boolean) {
        val w = window
        if (Build.VERSION.SDK_INT >= 30) {
            val light =
                WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            w.insetsController?.setSystemBarsAppearance(if (dark) 0 else light, light)
        } else {
            val lightFlags =
                View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or
                    View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
            val flags = w.decorView.systemUiVisibility
            w.decorView.systemUiVisibility =
                if (dark) flags and lightFlags.inv() else flags or lightFlags
        }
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
            w.attributes =
                w.attributes.apply {
                    layoutInDisplayCutoutMode =
                        if (Build.VERSION.SDK_INT >= 30) {
                            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                        } else {
                            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                        }
                }
        }
        // Bar icons follow the appearance (`barIcons`).
        if (Build.VERSION.SDK_INT >= 30) {
            w.setDecorFitsSystemWindows(false)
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
            val callback =
                OnBackInvokedCallback {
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

    /** Answers to `morpho-permissions` requests. */
    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<String>,
        grantResults: IntArray,
    ) {
        if (!MorphoPermissions.onResult(requestCode, grantResults)) {
            super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        }
    }

    /** What the user chose in a picker of `morpho-files`. */
    override fun onActivityResult(
        requestCode: Int,
        resultCode: Int,
        data: Intent?,
    ) {
        if (!MorphoFiles.onResult(requestCode, resultCode, data)) {
            super.onActivityResult(requestCode, resultCode, data)
        }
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
        reportAppearance()
        reportLocale()
    }

    override fun onResume() {
        super.onResume()
        // "Remove animations", the 24-hour clock and the time zone change no
        // configuration: read them again here.
        reportAppearance()
        reportLocale()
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
