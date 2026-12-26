// @contract
// Owned state:    pending OS-notification click route & thin platform delivery callbacks (policy lives in crates/lindo-core)
// Inputs/Events:  evaluateAndDeliver, reset, publishOpenMessagesRoute, consumeOpenMessagesRoute
// Forbidden:      duplicating unread delta/cooldown/baseline policy in Kotlin
// Log tag:        [notify.local_bridge]
// Targeted test:  scripts/fast-verify.sh --compose-only

package do_.linux.lindo.core.notify

import do_.linux.lindo.core.NativeLindoCoreBridge
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonPrimitive

data class LocalNotificationDecision(
    val shouldNotify: Boolean,
    val title: String,
    val body: String,
    val routeTab: String,
    val totalDelta: Int,
    val reason: String
)

/**
 * Single-track Kotlin facade for `crates/lindo-core`'s `LocalNotificationPolicyState`.
 *
 * All baseline seeding, per-channel delta computation, 1->1 unread notification ID tracking,
 * foreground-surface suppression, coalescing cooldown, and Chinese notification copy live
 * strictly inside `crates/lindo-core/src/stores/local_notify.rs`.
 */
object LocalMessageNotificationBridge {
    val pendingOpenMessagesRouteTab = MutableStateFlow<String?>(null)

    @Volatile
    var onDeliver: ((title: String, body: String, routeTab: String) -> Unit)? = null

    @Volatile
    var onRequestPermissionIfNeeded: (() -> Unit)? = null

    fun normalizeRouteTab(raw: String?): String = when (raw?.trim()?.lowercase()) {
        "pm" -> "pm"
        "chat" -> "chat"
        else -> "notifications"
    }

    fun publishOpenMessagesRoute(rawRouteTab: String?) {
        pendingOpenMessagesRouteTab.value = normalizeRouteTab(rawRouteTab)
    }

    fun consumeOpenMessagesRoute(expected: String? = null): String? {
        val current = pendingOpenMessagesRouteTab.value ?: return null
        if (expected != null && current != expected) return null
        pendingOpenMessagesRouteTab.compareAndSet(current, null)
        return current
    }

    fun evaluateAndDeliver(
        owner: String,
        notifications: Int,
        privateMessages: Int,
        chatUnread: Int,
        appInForeground: Boolean,
        activeSurface: String,
        enabled: Boolean = true,
        forumReady: Boolean = true,
        chatReady: Boolean = true,
        latestNotificationId: Long = 0L,
        latestActor: String = "",
        latestTitle: String = "",
        nowMs: Long = System.currentTimeMillis(),
        scope: String = "android"
    ): LocalNotificationDecision? {
        val res = NativeLindoCoreBridge.callSyncObjectOrNull(
            "ug_local_notify_evaluate",
            buildJsonObject {
                put("scope", JsonPrimitive(scope))
                put("owner", JsonPrimitive(owner))
                put("notifications", JsonPrimitive(notifications.coerceAtLeast(0)))
                put("privateMessages", JsonPrimitive(privateMessages.coerceAtLeast(0)))
                put("chatUnread", JsonPrimitive(chatUnread.coerceAtLeast(0)))
                put("appInForeground", JsonPrimitive(appInForeground))
                put("activeSurface", JsonPrimitive(activeSurface))
                put("enabled", JsonPrimitive(enabled))
                put("forumReady", JsonPrimitive(forumReady))
                put("chatReady", JsonPrimitive(chatReady))
                put("latestNotificationId", JsonPrimitive(latestNotificationId.coerceAtLeast(0L)))
                put("latestActor", JsonPrimitive(latestActor))
                put("latestTitle", JsonPrimitive(latestTitle))
                put("nowMs", JsonPrimitive(nowMs.coerceAtLeast(0L)))
            }
        ) ?: return null

        val decision = LocalNotificationDecision(
            shouldNotify = res["shouldNotify"]?.jsonPrimitive?.booleanOrNull == true,
            title = res["title"]?.jsonPrimitive?.contentOrNull.orEmpty(),
            body = res["body"]?.jsonPrimitive?.contentOrNull.orEmpty(),
            routeTab = res["routeTab"]?.jsonPrimitive?.contentOrNull.orEmpty(),
            totalDelta = res["totalDelta"]?.jsonPrimitive?.intOrNull ?: 0,
            reason = res["reason"]?.jsonPrimitive?.contentOrNull.orEmpty()
        )
        if (decision.shouldNotify && decision.body.isNotBlank()) {
            onDeliver?.invoke(
                decision.title.ifBlank { "Lindo 消息中心" },
                decision.body,
                normalizeRouteTab(decision.routeTab)
            )
        }
        return decision
    }

    fun reset(scope: String = "android") {
        runCatching {
            NativeLindoCoreBridge.callSync(
                "ug_local_notify_reset",
                buildJsonObject { put("scope", JsonPrimitive(scope)) }
            )
        }
    }
}
