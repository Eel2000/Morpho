package dev.morpho

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.SystemClock

/**
 * Local notifications for `morpho-notifications`: shown now, or later
 * through [AlarmManager] and [MorphoNotificationReceiver] (declared in the
 * host's manifest). Tapping one opens the app.
 */
internal object MorphoNotifications {
    private const val CHANNEL = "morpho"

    /** Shows notification [id] now, or in [delayMillis]. */
    @JvmStatic
    fun show(
        context: Context,
        id: Int,
        title: String,
        body: String,
        delayMillis: Long,
    ) {
        if (delayMillis <= 0) {
            post(context, id, title, body)
            return
        }
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        alarms.setAndAllowWhileIdle(
            AlarmManager.ELAPSED_REALTIME_WAKEUP,
            SystemClock.elapsedRealtime() + delayMillis,
            alarm(context, id, title, body),
        )
    }

    /** Removes notification [id], shown or still waiting. */
    @JvmStatic
    fun cancel(
        context: Context,
        id: Int,
    ) {
        context.getSystemService(NotificationManager::class.java)?.cancel(id)
        context.getSystemService(AlarmManager::class.java)?.cancel(alarm(context, id, "", ""))
    }

    private fun alarm(
        context: Context,
        id: Int,
        title: String,
        body: String,
    ): PendingIntent {
        val intent =
            Intent(context, MorphoNotificationReceiver::class.java)
                .putExtra("id", id)
                .putExtra("title", title)
                .putExtra("body", body)
        return PendingIntent.getBroadcast(
            context,
            id,
            intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    fun post(
        context: Context,
        id: Int,
        title: String,
        body: String,
    ) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (manager.getNotificationChannel(CHANNEL) == null) {
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL, "Notifications", NotificationManager.IMPORTANCE_DEFAULT),
            )
        }
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName)
        val builder =
            Notification
                .Builder(context, CHANNEL)
                .setSmallIcon(context.applicationInfo.icon)
                .setContentTitle(title)
                .setContentText(body)
                .setAutoCancel(true)
        if (open != null) {
            builder.setContentIntent(
                PendingIntent.getActivity(context, id, open, PendingIntent.FLAG_IMMUTABLE),
            )
        }
        try {
            manager.notify(id, builder.build())
        } catch (e: SecurityException) {
            // Android 13+ without POST_NOTIFICATIONS: nothing to show.
        }
    }
}

/** Shows a notification [MorphoNotifications.show] scheduled. */
class MorphoNotificationReceiver : BroadcastReceiver() {
    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        MorphoNotifications.post(
            context,
            intent.getIntExtra("id", 0),
            intent.getStringExtra("title") ?: "",
            intent.getStringExtra("body") ?: "",
        )
    }
}
