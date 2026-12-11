package dev.morpho

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings

/**
 * Runtime permissions for `morpho-permissions`. A permission must also be
 * in the app's manifest (`[package.metadata.morpho] android-permissions`),
 * or Android denies it at once.
 */
internal object MorphoPermissions {
    private const val GRANTED = 0
    private const val DENIED = 1

    /** Request codes in flight, and the Rust call each answers. */
    private val pending = HashMap<Int, Long>()
    private var nextCode = 0x4d00

    /** 0 granted, 1 denied. */
    @JvmStatic
    fun status(
        context: Context,
        permission: String,
    ): Int {
        // Notifications need no permission before Android 13.
        if (permission == "android.permission.POST_NOTIFICATIONS" && Build.VERSION.SDK_INT < 33) {
            return GRANTED
        }
        return if (context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) {
            GRANTED
        } else {
            DENIED
        }
    }

    /** Asks for [permissions]; answers Rust's call [id] with one status each. */
    @JvmStatic
    fun request(
        context: Context,
        permissions: Array<String>,
        id: Long,
    ) {
        val statuses = permissions.map { status(context, it) }
        val activity = MorphoPlatform.activity()
        if (statuses.all { it == GRANTED } || activity == null) {
            MorphoPlatform.result(id, if (activity == null) 1 else 0, statuses.toIntArray())
            return
        }
        val code = nextCode
        nextCode = if (nextCode >= 0x4dff) 0x4d00 else nextCode + 1
        pending[code] = id
        activity.requestPermissions(permissions, code)
    }

    /** Opens the app's page in Settings. */
    @JvmStatic
    fun openSettings(context: Context) {
        val intent =
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS)
                .setData(Uri.fromParts("package", context.packageName, null))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        context.startActivity(intent)
    }

    /** The activity's `onRequestPermissionsResult`. False if not ours. */
    fun onResult(
        code: Int,
        grants: IntArray,
    ): Boolean {
        val id = pending.remove(code) ?: return false
        val statuses =
            IntArray(grants.size) {
                if (grants[it] == PackageManager.PERMISSION_GRANTED) GRANTED else DENIED
            }
        MorphoPlatform.result(id, 0, statuses)
        return true
    }
}
