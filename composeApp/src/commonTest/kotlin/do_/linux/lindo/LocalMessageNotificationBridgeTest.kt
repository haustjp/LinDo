package do_.linux.lindo

import do_.linux.lindo.core.notify.LocalMessageNotificationBridge
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class LocalMessageNotificationBridgeTest {
    private val testScope = "android_test_local_notify"

    @BeforeTest
    fun setUp() {
        LocalMessageNotificationBridge.onDeliver = null
        LocalMessageNotificationBridge.onDeliverWithBadge = null
        LocalMessageNotificationBridge.onSyncBadgeAndClear = null
        LocalMessageNotificationBridge.consumeOpenMessagesRoute()
        LocalMessageNotificationBridge.reset(scope = testScope)
    }

    @AfterTest
    fun tearDown() {
        LocalMessageNotificationBridge.onDeliver = null
        LocalMessageNotificationBridge.onDeliverWithBadge = null
        LocalMessageNotificationBridge.onSyncBadgeAndClear = null
        LocalMessageNotificationBridge.consumeOpenMessagesRoute()
        LocalMessageNotificationBridge.reset(scope = testScope)
    }

    @Test
    fun coldStartSeedsWithoutSpamAndAlertsOnNewMessagesAndSuppressionRules() {
        val delivered = mutableListOf<Triple<String, String, String>>()
        LocalMessageNotificationBridge.onDeliver = { title, body, routeTab ->
            delivered.add(Triple(title, body, routeTab))
        }

        // 1. Cold start baseline with existing historical unreads must NEVER spam
        val baseline = assertNotNull(
            LocalMessageNotificationBridge.evaluateAndDeliver(
                owner = "jedilus",
                notifications = 3,
                privateMessages = 1,
                chatUnread = 2,
                appInForeground = true,
                activeSurface = "other",
                latestNotificationId = 100L,
                latestActor = "alice",
                latestTitle = "旧通知",
                nowMs = 1_000_000L,
                scope = testScope
            )
        )
        assertFalse(baseline.shouldNotify)
        assertEquals("baseline_seeded", baseline.reason)
        assertTrue(delivered.isEmpty())

        // 2. Single new notification arrives while on Home -> delivers rich copy routed to notifications
        val newNotif = assertNotNull(
            LocalMessageNotificationBridge.evaluateAndDeliver(
                owner = "jedilus",
                notifications = 4,
                privateMessages = 1,
                chatUnread = 2,
                appInForeground = true,
                activeSurface = "other",
                latestNotificationId = 101L,
                latestActor = "bob",
                latestTitle = "回复了你的帖子",
                nowMs = 1_010_000L,
                scope = testScope
            )
        )
        assertTrue(newNotif.shouldNotify)
        assertEquals("notifications", newNotif.routeTab)
        assertEquals(1, delivered.size)
        assertTrue(delivered.last().second.contains("@bob"))

        // 3. Viewing messages_notifications in foreground suppresses notification alert,
        //    but a new PM still triggers an alert routed to pm.
        val suppressedNotif = assertNotNull(
            LocalMessageNotificationBridge.evaluateAndDeliver(
                owner = "jedilus",
                notifications = 5,
                privateMessages = 1,
                chatUnread = 2,
                appInForeground = true,
                activeSurface = "messages_notifications",
                latestNotificationId = 102L,
                nowMs = 1_020_000L,
                scope = testScope
            )
        )
        assertFalse(suppressedNotif.shouldNotify)
        assertEquals("active_surface_suppressed", suppressedNotif.reason)
        assertEquals(1, delivered.size)

        val pmWhileViewingNotifs = assertNotNull(
            LocalMessageNotificationBridge.evaluateAndDeliver(
                owner = "jedilus",
                notifications = 5,
                privateMessages = 2,
                chatUnread = 2,
                appInForeground = true,
                activeSurface = "messages_notifications",
                nowMs = 1_030_000L,
                scope = testScope
            )
        )
        assertTrue(pmWhileViewingNotifs.shouldNotify)
        assertEquals("pm", pmWhileViewingNotifs.routeTab)
        assertEquals(2, delivered.size)

        // 4. Background arrival alerts even when activeSurface was messages_chat
        val bgChat = assertNotNull(
            LocalMessageNotificationBridge.evaluateAndDeliver(
                owner = "jedilus",
                notifications = 5,
                privateMessages = 2,
                chatUnread = 3,
                appInForeground = false,
                activeSurface = "messages_chat",
                nowMs = 1_040_000L,
                scope = testScope
            )
        )
        assertTrue(bgChat.shouldNotify)
        assertEquals("chat", bgChat.routeTab)
        assertEquals(3, delivered.size)

        // 5. Same-count 1->1 notification ID replacement still notifies
        // First settle at notifications=1 with already-seen ID 102L (no new alert),
        // then observe a different unread notification ID 201L at the same count=1 -> notifies.
        LocalMessageNotificationBridge.evaluateAndDeliver(
            owner = "jedilus",
            notifications = 1,
            privateMessages = 0,
            chatUnread = 0,
            appInForeground = true,
            activeSurface = "other",
            latestNotificationId = 102L,
            nowMs = 1_050_000L,
            scope = testScope
        )
        assertEquals(3, delivered.size)
        val replaced = assertNotNull(
            LocalMessageNotificationBridge.evaluateAndDeliver(
                owner = "jedilus",
                notifications = 1,
                privateMessages = 0,
                chatUnread = 0,
                appInForeground = true,
                activeSurface = "other",
                latestNotificationId = 201L,
                latestActor = "carol",
                latestTitle = "新的提及",
                nowMs = 1_060_000L,
                scope = testScope
            )
        )
        assertTrue(replaced.shouldNotify)
        assertEquals(4, delivered.size)
        assertTrue(delivered.last().second.contains("@carol"))
    }

    @Test
    fun pendingOpenMessagesRouteNormalizesAndConsumesOnce() {
        LocalMessageNotificationBridge.publishOpenMessagesRoute("PM")
        assertEquals("pm", LocalMessageNotificationBridge.consumeOpenMessagesRoute())
        assertNull(LocalMessageNotificationBridge.consumeOpenMessagesRoute())

        LocalMessageNotificationBridge.publishOpenMessagesRoute("unknown_value")
        assertEquals("notifications", LocalMessageNotificationBridge.consumeOpenMessagesRoute())
        assertNull(LocalMessageNotificationBridge.consumeOpenMessagesRoute())
    }

    @Test
    fun clearingAllUnreadOrViewingMessagesEmitsBadgeClearCallback() {
        val syncEvents = mutableListOf<Triple<Int, Boolean, List<String>>>()
        LocalMessageNotificationBridge.onSyncBadgeAndClear = { badge, clearAll, slots ->
            syncEvents.add(Triple(badge, clearAll, slots))
        }

        // Seed 1 unread notification
        LocalMessageNotificationBridge.evaluateAndDeliver(
            owner = "jedilus",
            notifications = 1,
            privateMessages = 0,
            chatUnread = 0,
            appInForeground = true,
            activeSurface = "other",
            latestNotificationId = 301L,
            nowMs = 2_000_000L,
            scope = testScope
        )
        syncEvents.clear()

        // User opens Messages -> Notifications tab -> cancels notifications slot immediately
        val viewing = assertNotNull(
            LocalMessageNotificationBridge.evaluateAndDeliver(
                owner = "jedilus",
                notifications = 1,
                privateMessages = 0,
                chatUnread = 0,
                appInForeground = true,
                activeSurface = "messages_notifications",
                latestNotificationId = 301L,
                nowMs = 2_002_000L,
                scope = testScope
            )
        )
        assertFalse(viewing.clearAllDelivered)
        assertTrue(viewing.clearDeliveredSlots.contains("notifications"))
        assertTrue(syncEvents.last().third.contains("notifications"))

        // User marks all read -> badge=0 + clearAllDelivered=true removes launcher red dot
        val cleared = assertNotNull(
            LocalMessageNotificationBridge.evaluateAndDeliver(
                owner = "jedilus",
                notifications = 0,
                privateMessages = 0,
                chatUnread = 0,
                appInForeground = true,
                activeSurface = "messages_notifications",
                latestNotificationId = 0L,
                nowMs = 2_005_000L,
                scope = testScope
            )
        )
        assertEquals(0, cleared.badgeCount)
        assertTrue(cleared.clearAllDelivered)
        assertEquals(0, syncEvents.last().first)
        assertTrue(syncEvents.last().second)
    }
}
