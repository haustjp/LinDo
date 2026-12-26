// @contract
// Owned state:    none (thin Android NotificationChannel + NotificationCompat delivery adapter)
// Inputs/Events:  install, handleIntent, uninstall
// Forbidden:      duplicating unread delta/cooldown/suppression policy here (delegated to crates/lindo-core)
// Log tag:        [android.local_notify]
// Targeted test:  scripts/fast-verify.sh --compose-only

package do_.linux.lindo

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.ComponentActivity
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import do_.linux.lindo.core.diagnostics.DiagnosticCategory
import do_.linux.lindo.core.diagnostics.LinDoDiagnosticLogger
import do_.linux.lindo.core.notify.LocalMessageNotificationBridge
import java.lang.ref.WeakReference

internal object AndroidLocalNotificationBridge {
    private const val CHANNEL_ID = "lindo_messages"
    private const val CHANNEL_NAME = "消息中心提醒"
    private const val CHANNEL_DESC = "社区通知、站内私信与聊天有新消息时的本地提醒"
    private const val NOTIFICATION_ID = 0x4C440101
    private const val REQ_CODE_POST_NOTIFICATIONS = 0x4C44
    private const val PREF_PERMISSION_ASKED = "lindo_local_notif_perm_asked_v1"
    const val EXTRA_OPEN_MESSAGES_ROUTE_TAB = "lindo_open_messages_route_tab"

    @Volatile
    private var activityRef: WeakReference<ComponentActivity>? = null

    fun install(activity: ComponentActivity, prefs: SharedPreferences) {
        val appContext = activity.applicationContext
        activityRef = WeakReference(activity)
        ensureChannel(appContext)

        LocalMessageNotificationBridge.onRequestPermissionIfNeeded = {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                val granted = ContextCompat.checkSelfPermission(
                    appContext,
                    Manifest.permission.POST_NOTIFICATIONS
                ) == PackageManager.PERMISSION_GRANTED
                if (!granted && !prefs.getBoolean(PREF_PERMISSION_ASKED, false)) {
                    val host = activityRef?.get()
                    if (host != null && !host.isFinishing && !host.isDestroyed) {
                        prefs.edit().putBoolean(PREF_PERMISSION_ASKED, true).apply()
                        runCatching {
                            ActivityCompat.requestPermissions(
                                host,
                                arrayOf(Manifest.permission.POST_NOTIFICATIONS),
                                REQ_CODE_POST_NOTIFICATIONS
                            )
                        }
                    }
                }
            }
        }

        LocalMessageNotificationBridge.onDeliver = { title, body, routeTab ->
            postNotification(appContext, title, body, routeTab)
        }
    }

    fun uninstall(activity: ComponentActivity) {
        if (activityRef?.get() === activity) {
            activityRef = null
            LocalMessageNotificationBridge.onRequestPermissionIfNeeded = null
            LocalMessageNotificationBridge.onDeliver = null
        }
    }

    fun handleIntent(intent: Intent?): Boolean {
        if (intent == null) return false
        val raw = intent.getStringExtra(EXTRA_OPEN_MESSAGES_ROUTE_TAB)?.trim()
        if (raw.isNullOrEmpty()) return false
        intent.removeExtra(EXTRA_OPEN_MESSAGES_ROUTE_TAB)
        LocalMessageNotificationBridge.publishOpenMessagesRoute(raw)
        LinDoDiagnosticLogger.info(
            DiagnosticCategory.SYSTEM,
            "LocalNotify",
            "Opened Messages Center from OS notification (routeTab=$raw)"
        )
        return true
    }

    private fun ensureChannel(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        val channel = NotificationChannel(
            CHANNEL_ID,
            CHANNEL_NAME,
            NotificationManager.IMPORTANCE_DEFAULT
        ).apply {
            description = CHANNEL_DESC
            setShowBadge(true)
        }
        runCatching { manager.createNotificationChannel(channel) }
    }

    private fun postNotification(context: Context, title: String, body: String, routeTab: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val granted = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.POST_NOTIFICATIONS
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) return
        }
        val manager = NotificationManagerCompat.from(context)
        if (!manager.areNotificationsEnabled()) return
        ensureChannel(context)

        val openIntent = Intent(context, MainActivity::class.java).apply {
            action = Intent.ACTION_MAIN
            addCategory(Intent.CATEGORY_LAUNCHER)
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            putExtra(EXTRA_OPEN_MESSAGES_ROUTE_TAB, routeTab)
        }
        val pendingFlags = PendingIntent.FLAG_UPDATE_CURRENT or
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
        val contentIntent = PendingIntent.getActivity(
            context,
            NOTIFICATION_ID,
            openIntent,
            pendingFlags
        )

        val notification = NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_lindo_emblem_mono)
            .setContentTitle(title.ifBlank { "Lindo 消息中心" })
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setAutoCancel(true)
            .setContentIntent(contentIntent)
            .build()

        runCatching { manager.notify(NOTIFICATION_ID, notification) }
            .onFailure { err ->
                LinDoDiagnosticLogger.warn(
                    DiagnosticCategory.SYSTEM,
                    "LocalNotify",
                    "Android local notification post failed: ${err.message}"
                )
            }
    }
}
