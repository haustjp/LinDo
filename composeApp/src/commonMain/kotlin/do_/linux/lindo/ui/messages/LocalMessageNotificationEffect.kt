// @contract
// Owned state:    none (thin Compose effect bridging unread counts & OS-notification click routing)
// Inputs/Events:  LinDoLocalMessageNotificationEffect
// Forbidden:      duplicating unread delta/cooldown policy in Compose; keep LinDoApp bytecode slim
// Log tag:        [ui.messages.local_notify]
// Targeted test:  scripts/fast-verify.sh --compose-only

package do_.linux.lindo.ui.messages

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import do_.linux.lindo.core.connect.UserPresenceService
import do_.linux.lindo.core.copy.MessagesSubTab
import do_.linux.lindo.core.network.LinuxDoRepository
import do_.linux.lindo.core.notify.LocalMessageNotificationBridge
import do_.linux.lindo.ui.CommunityPage
import do_.linux.lindo.ui.navigation.MainTab

@Composable
internal fun LinDoLocalMessageNotificationEffect(
    isAuthorized: Boolean,
    homeReady: Boolean,
    username: String,
    notificationCount: Int,
    pmUnreadCount: Int,
    chatUnreadCount: Int,
    forumReady: Boolean,
    chatReady: Boolean,
    unreadSyncGeneration: Long,
    currentTab: MainTab,
    messagesSubTab: MessagesSubTab,
    communityPage: CommunityPage?,
    onOpenMessagesRoute: (MessagesSubTab) -> Unit
) {
    val latestTab by rememberUpdatedState(currentTab)
    val latestSubTab by rememberUpdatedState(messagesSubTab)
    val latestCommunityPage by rememberUpdatedState(communityPage)
    val latestOpenRoute by rememberUpdatedState(onOpenMessagesRoute)

    var activeOwner by remember { mutableStateOf("") }

    LaunchedEffect(isAuthorized, homeReady) {
        if (isAuthorized && homeReady) {
            LocalMessageNotificationBridge.onRequestPermissionIfNeeded?.invoke()
        }
    }

    LaunchedEffect(
        isAuthorized,
        homeReady,
        username,
        notificationCount,
        pmUnreadCount,
        chatUnreadCount,
        forumReady,
        chatReady,
        unreadSyncGeneration
    ) {
        val cleanOwner = username.trim()
        if (!isAuthorized || cleanOwner.isEmpty()) {
            if (activeOwner.isNotEmpty()) {
                activeOwner = ""
                LocalMessageNotificationBridge.reset()
            }
            return@LaunchedEffect
        }
        if (!homeReady) return@LaunchedEffect
        activeOwner = cleanOwner
        val activeSurface = when {
            latestCommunityPage == CommunityPage.CHAT -> "messages_chat"
            latestTab != MainTab.MESSAGES -> "other"
            latestSubTab == MessagesSubTab.CHAT -> "messages_chat"
            latestSubTab == MessagesSubTab.PRIVATE_MESSAGES -> "messages_pm"
            else -> "messages_notifications"
        }
        val latestNotif = if (notificationCount > 0) {
            LinuxDoRepository.getCachedRecentNotifications(cleanOwner)
                .firstOrNull { !it.read && !it.isPrivateMessage }
        } else {
            null
        }
        LocalMessageNotificationBridge.evaluateAndDeliver(
            owner = cleanOwner,
            notifications = notificationCount,
            privateMessages = pmUnreadCount,
            chatUnread = chatUnreadCount,
            appInForeground = UserPresenceService.isForeground,
            activeSurface = activeSurface,
            enabled = true,
            forumReady = forumReady,
            chatReady = chatReady,
            latestNotificationId = latestNotif?.id?.toLong() ?: 0L,
            latestActor = latestNotif?.actorUsername.orEmpty(),
            latestTitle = latestNotif?.title.orEmpty()
        )
    }

    val pendingRoute by LocalMessageNotificationBridge.pendingOpenMessagesRouteTab.collectAsState()
    LaunchedEffect(pendingRoute, isAuthorized, homeReady) {
        val raw = pendingRoute ?: return@LaunchedEffect
        if (!isAuthorized || !homeReady) return@LaunchedEffect
        val consumed = LocalMessageNotificationBridge.consumeOpenMessagesRoute(raw) ?: return@LaunchedEffect
        val targetSubTab = when (consumed) {
            "pm" -> MessagesSubTab.PRIVATE_MESSAGES
            "chat" -> MessagesSubTab.CHAT
            else -> MessagesSubTab.NOTIFICATIONS
        }
        latestOpenRoute(targetSubTab)
    }
}
