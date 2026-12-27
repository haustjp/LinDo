package do_.linux.lindo.ui

import do_.linux.lindo.ui.components.LocalAllowAvatarLookup
import do_.linux.lindo.ui.profile.ProfileBadgesTwoRowWall
import do_.linux.lindo.ui.theme.*
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.dp
import do_.linux.lindo.core.model.GrantedBadge
import do_.linux.lindo.core.network.ChatChannel
import kotlin.test.*

@OptIn(ExperimentalTestApi::class)
class CommunityPanelUiTest {
    @Test fun routesAndLocalDirectory() = runDesktopComposeUiTest(width = 460, height = 700) {
        val state = CommunityPanelState("reader")
        assertFalse(state.open("https://connect.linux.do/"))
        assertFalse(state.open("https://linux.do/chat/c/-/4/t/5"))
        assertTrue(state.open("https://linux.do/chat/c/-/7"))
        assertEquals(7, state.channel)
        state.back()
        state.channels = listOf(ChatChannel(7, "园丁", true, 2))
        var opened = ""
        setContent {
            CompositionLocalProvider(
                LocalPalette provides buildLinDoPalette(false),
                LocalAllowAvatarLookup provides false,
                LocalLinDoAnimations provides false
            ) {
                CommunityPanel(state) { opened = it }
            }
        }
        onNodeWithText("园丁").assertExists()
        onNodeWithContentDescription("2 条未读").assertExists()
        onAllNodesWithText("网页版").assertCountEquals(0)
        runOnIdle { state.open("https://wiki.linux.do/") }
        onNodeWithText("信任等级").performClick()
        assertEquals("https://wiki.linux.do/LinuxDo/trustlevel", opened)
        runOnIdle { state.open("https://linux.do/apps") }
        onNodeWithText("浏览全部微应用").performClick()
        assertEquals("https://linux.do/apps", opened)
        onNodeWithText("常用服务").assertExists()
        onNodeWithText("LD Hub").performClick()
        assertEquals("https://hub.linux.do/", opened)

        // Embedded Messages->Chat room open must close the panel directly on back() without dropping into standalone directory
        runOnIdle {
            state.openRoomFromMessagesTab(7)
            assertEquals(CommunityPage.CHAT, state.page)
            assertEquals(7, state.channel)
            state.back()
            assertNull(state.channel)
            assertNull(state.page)
        }
    }

    @Test fun profileBadgesTwoRowWallCapsAtTwoRowsAndKeepsEmptyFallback() = runDesktopComposeUiTest(width = 360, height = 400) {
        val manyBadges = List(12) { idx ->
            GrantedBadge(
                id = idx + 1,
                name = if (idx % 2 == 0) "社区核心活跃勋章${idx + 1}" else "Badge ${idx + 1}",
                description = "",
                count = if (idx == 0) 4 else 1
            )
        }
        var currentBadges by mutableStateOf<List<GrantedBadge>>(emptyList())
        var openedAllCount = 0
        setContent {
            CompositionLocalProvider(LocalPalette provides buildLinDoPalette(false)) {
                Box(Modifier.width(320.dp)) {
                    ProfileBadgesTwoRowWall(
                        badges = currentBadges,
                        totalCount = currentBadges.size,
                        onInspectBadge = {},
                        onOpenBadgesCenter = { openedAllCount += 1 }
                    )
                }
            }
        }
        waitForIdle()
        // 1. 0 badges -> single [徽章] fallback with no right-edge fade
        onNodeWithText("徽章").assertExists()
        onNodeWithTag("profile_badges_right_fade").assertDoesNotExist()
        onNodeWithTag("profile_badges_all_btn").performClick()
        assertEquals(1, openedAllCount)

        // 2. Few static badges -> fits in <= 2 rows with no horizontal overflow fade
        runOnIdle { currentBadges = manyBadges.take(1) }
        waitForIdle()
        onNodeWithTag("profile_badges_right_fade").assertDoesNotExist()

        // 3. Overflowing 12 badges -> capped at 2 rows, compact ~1-badge peek (truncates tail badges), shows right fade
        runOnIdle { currentBadges = manyBadges }
        waitForIdle()
        val wallBounds = onNodeWithTag("profile_badges_two_row").fetchSemanticsNode().boundsInRoot
        val allBtnNode = onNodeWithTag("profile_badges_all_btn")
        val allBtnBounds = allBtnNode.fetchSemanticsNode().boundsInRoot
        assertTrue(
            wallBounds.height <= allBtnBounds.height * 2.5f + 16f,
            "ProfileBadgesTwoRowWall must never wrap to 3+ rows (wallHeight=${wallBounds.height}, pillHeight=${allBtnBounds.height})"
        )
        onNodeWithTag("profile_badges_right_fade").assertExists()
        // Badge 12 must remain unplaced (not displayed), and horizontal peek stays compact (~1 badge + total pill)
        onNodeWithText("Badge 12").assertIsNotDisplayed()
        val allSem = allBtnNode.fetchSemanticsNode()
        val allUnclippedRight = allSem.positionInRoot.x + allSem.size.width
        assertTrue(
            allUnclippedRight > wallBounds.right && allUnclippedRight <= wallBounds.right + 260f,
            "Overflow peek must extend moderately past viewport right edge (allUnclippedRight=$allUnclippedRight, wallRight=${wallBounds.right})"
        )
        allBtnNode.performScrollTo().performClick()
        assertEquals(2, openedAllCount)
    }

    @Test fun chatAvatarTapInspectsSharedUserCardAndHidesChatButtonOnlyForCurrentDmPeer() = runDesktopComposeUiTest(width = 420, height = 720) {
        val auth = do_.linux.lindo.core.session.UserApiKeyAuthManager
        val oldExecutor = auth.webViewHttpExecutor
        val oldReqBrowser = auth.requireBrowserTransportOnly
        val oldPlatformHandles = auth.platformHandlesChallengeAndRateLimit
        try {
            auth.requireBrowserTransportOnly = true
            auth.platformHandlesChallengeAndRateLimit = true
            auth.restorePersistedSession(
                do_.linux.lindo.core.session.AuthenticatedUserProfile(
                    userId = 1,
                    username = "reader",
                    displayName = "Reader",
                    trustLevel = 2
                ),
                null,
                "_t=fixture"
            )
            do_.linux.lindo.core.network.LinuxDoRepository.clearTransientRateLimit()
            do_.linux.lindo.core.network.LinuxDoRepository.clearChallengeCooldown()
            auth.webViewHttpExecutor = { url, _, _, _ ->
                when {
                    url.contains("/chat/api/channels/10/messages") ->
                        200 to """{"messages":[{"id":101,"message":"hi dm","created_at":"2026-12-26T08:00:00Z","user":{"username":"alice","name":"Alice"}}]}"""
                    url.contains("/chat/api/channels/20/messages") ->
                        200 to """{"messages":[{"id":201,"message":"hi group","created_at":"2026-12-26T08:01:00Z","user":{"username":"bob","name":"Bob"}}]}"""
                    else -> 200 to "{}"
                }
            }
            val state = CommunityPanelState("reader").apply {
                channels = listOf(
                    ChatChannel(id = 10, title = "Alice", direct = true, unread = 0, peer = "alice"),
                    ChatChannel(id = 20, title = "大厅频道", direct = false, unread = 0, peer = null)
                )
                openRoomFromMessagesTab(10)
            }
            val inspected = mutableListOf<Pair<String, Boolean>>()
            setContent {
                CompositionLocalProvider(
                    LocalPalette provides buildLinDoPalette(false),
                    LocalAllowAvatarLookup provides false,
                    LocalLinDoAnimations provides false
                ) {
                    CommunityPanel(
                        state = state,
                        onInspectUser = { uname, hideChat -> inspected.add(uname to hideChat) },
                        web = {}
                    )
                }
            }
            waitUntil(timeoutMillis = 3000) {
                onAllNodesWithText("hi dm").fetchSemanticsNodes().isNotEmpty()
            }
            // In 1-on-1 DM with alice, tapping avatar AND tapping DM header title both open shared user card with hideChatAction = true
            val aliceNodes = onAllNodesWithContentDescription("查看 @alice", useUnmergedTree = true)
            assertTrue(aliceNodes.fetchSemanticsNodes().size >= 2)
            aliceNodes[0].performClick()
            assertEquals("alice" to true, inspected.last())
            onNodeWithText("Alice").performClick()
            assertEquals("alice" to true, inspected.last())
            assertEquals(2, inspected.size)

            // Switch to group channel: tapping bob's avatar/name opens shared user card with hideChatAction = false
            runOnIdle { state.openRoomFromMessagesTab(20) }
            waitUntil(timeoutMillis = 3000) {
                onAllNodesWithText("hi group").fetchSemanticsNodes().isNotEmpty()
            }
            onNodeWithText("bob").performClick()
            assertEquals("bob" to false, inspected.last())
            onAllNodesWithContentDescription("查看 @bob", useUnmergedTree = true).onFirst().performClick()
            assertEquals("bob" to false, inspected.last())
        } finally {
            auth.logout()
            auth.webViewHttpExecutor = oldExecutor
            auth.requireBrowserTransportOnly = oldReqBrowser
            auth.platformHandlesChallengeAndRateLimit = oldPlatformHandles
            do_.linux.lindo.core.cf.CookieSentinel.clearAll()
            do_.linux.lindo.core.network.LinuxDoRepository.clearAllLocalCaches()
            do_.linux.lindo.core.network.LinuxDoRepository.clearTransientRateLimit()
            do_.linux.lindo.core.network.LinuxDoRepository.clearChallengeCooldown()
        }
    }

    @Test fun messagesScreenSnapsScrolledListBackToTopOnReselectAndSubTabTap() = runDesktopComposeUiTest(width = 420, height = 720) {
        val lists = MessageLists("reader").apply {
            notifications.loaded = true
            notifications.items.value = List(30) { idx ->
                do_.linux.lindo.core.model.UserNotificationItem(
                    id = 500 - idx,
                    notificationType = 2,
                    read = true,
                    createdAtText = "2026-12-26T08:00:00Z",
                    topicId = 9000 + idx,
                    postNumber = 1,
                    title = "历史通知 #$idx",
                    actingUsername = "user$idx"
                )
            }
        }
        setContent {
            CompositionLocalProvider(
                LocalPalette provides buildLinDoPalette(false),
                LocalAllowAvatarLookup provides false,
                LocalLinDoAnimations provides false
            ) {
                do_.linux.lindo.ui.messages.CommunityMessagesScreen(
                    isAuthorized = true,
                    username = "reader",
                    globalUnreadCount = 0,
                    pmUnreadCount = 0,
                    lists = lists,
                    onRequestLogin = {},
                    onSelectTopicId = { _, _, _, _ -> },
                    onSelectMessageTopic = {},
                    onInspectUser = {},
                    onInspectBadge = {},
                    onManagePrivateMessages = {},
                    onOpenWebUrl = {},
                    onMarkedAllRead = {}
                )
            }
        }
        waitForIdle()
        // Scroll notifications down to item 15, then simulate tapping Messages tab (`reselectNonce++`) -> snaps back to 0
        runOnIdle {
            kotlinx.coroutines.runBlocking { lists.notifications.list.scrollToItem(15) }
        }
        waitForIdle()
        assertTrue(lists.notifications.list.firstVisibleItemIndex >= 10)

        runOnIdle { lists.reselectNonce++ }
        waitUntil(timeoutMillis = 3000) { lists.notifications.list.firstVisibleItemIndex == 0 }
        assertEquals(0, lists.notifications.list.firstVisibleItemIndex)

        // Scroll down again, then tap active "通知" subtab header -> also snaps back to 0
        runOnIdle {
            kotlinx.coroutines.runBlocking { lists.notifications.list.scrollToItem(12) }
        }
        waitForIdle()
        assertTrue(lists.notifications.list.firstVisibleItemIndex >= 8)
        onNodeWithText("通知").performClick()
        waitUntil(timeoutMillis = 3000) { lists.notifications.list.firstVisibleItemIndex == 0 }
        assertEquals(0, lists.notifications.list.firstVisibleItemIndex)
    }

    @Test fun profileScreenShowsBadgeSkeletonOnlyWhileLoadingAndNeverHangsForever() = runDesktopComposeUiTest(width = 420, height = 820) {
        var loadingProfile by mutableStateOf(true)
        val user = do_.linux.lindo.core.session.AuthenticatedUserProfile(
            userId = 7,
            username = "reader",
            displayName = "Reader",
            trustLevel = 2
        )
        setContent {
            CompositionLocalProvider(
                LocalPalette provides buildLinDoPalette(false),
                LocalAllowAvatarLookup provides false,
                LocalLinDoAnimations provides false
            ) {
                do_.linux.lindo.ui.profile.CommunityProfileScreen(
                    isDarkTheme = false,
                    fontScale = 1f,
                    enableAnimations = false,
                    isAuthorized = true,
                    currentUser = user,
                    fullProfile = null,
                    isLoadingProfile = loadingProfile,
                    onAutoRefreshProfile = {},
                    onToggleDark = {},
                    onChangeFontScale = {},
                    onToggleAnimations = {},
                    onOpenNotifications = {},
                    onOpenActivities = {},
                    onOpenBookmarks = {},
                    onOpenPrivateMessages = {},
                    onInspectBadge = {},
                    onOpenAuthSheet = {},
                    onRequestLogin = {},
                    onLogout = {}
                )
            }
        }
        waitForIdle()
        onNodeWithTag("profile_badges_skeleton").assertExists()
        onAllNodesWithTag("profile_badges_all_btn").assertCountEquals(0)

        runOnIdle { loadingProfile = false }
        waitForIdle()
        onAllNodesWithTag("profile_badges_skeleton").assertCountEquals(0)
        onNodeWithTag("profile_badges_all_btn").assertExists()
    }

    @Test fun multiImageLightboxSupportsSwipeButtonsAndTopicGalleryFiltering() = runDesktopComposeUiTest(width = 480, height = 800) {
        // 1. Multi-floor topic gallery collector excludes external webpage-linked images and deduplicates
        val posts = listOf(
            do_.linux.lindo.core.model.PostItemModel(
                id = 101,
                postNumber = 1,
                userId = 1,
                username = "op",
                displayName = "OP",
                avatarTemplate = "",
                createdAtText = "2026-12-27T00:00:00Z",
                cookedHtml = """<p><img src="https://cdn3.ldstatic.com/uploads/img1.png" alt="第一张"></p><p><a href="https://credit.linux.do/redpacket/123"><img src="https://cdn3.ldstatic.com/uploads/redpacket_cover.png" alt="红包封面"></a></p>"""
            ),
            do_.linux.lindo.core.model.PostItemModel(
                id = 102,
                postNumber = 2,
                userId = 2,
                username = "replier",
                displayName = "Replier",
                avatarTemplate = "",
                createdAtText = "2026-12-27T00:01:00Z",
                cookedHtml = """<p><img src="https://cdn3.ldstatic.com/uploads/img2.png" alt="第二张"></p><p><img src="https://cdn3.ldstatic.com/uploads/img3.png" alt="第三张"></p>"""
            )
        )
        val topicGallery = collectAllImagesFromTopicPosts(posts)
        assertNotNull(topicGallery)
        assertEquals(
            listOf(
                "https://cdn3.ldstatic.com/uploads/img1.png",
                "https://cdn3.ldstatic.com/uploads/img2.png",
                "https://cdn3.ldstatic.com/uploads/img3.png"
            ),
            topicGallery.urls
        )

        // 2. PostImageLightboxDialog supports continuous left/right swiping via HorizontalPager AND prev/next buttons
        setContent {
            CompositionLocalProvider(
                LocalPalette provides buildLinDoPalette(false),
                LocalLinDoAnimations provides false
            ) {
                PostImageLightboxDialog(
                    gallery = topicGallery,
                    initialIndex = 0,
                    onOpenLink = {},
                    onDismiss = {}
                )
            }
        }
        waitForIdle()
        onNodeWithTag("lightbox_bottom_dock").assertExists()
        onNodeWithTag("lightbox_pager_capsule").assertExists()
        onNodeWithTag("lightbox_action_capsule").assertExists()
        onNodeWithText("1 / 3").assertExists()
        // Dual Liquid Glass islands sit side-by-side on the SAME single bottom row (left pager, right actions)
        val capsuleBounds = onNodeWithTag("lightbox_pager_capsule").fetchSemanticsNode().boundsInRoot
        val actionBounds = onNodeWithTag("lightbox_action_capsule").fetchSemanticsNode().boundsInRoot
        val prevBounds = onNodeWithTag("lightbox_prev_btn").fetchSemanticsNode().boundsInRoot
        val nextBounds = onNodeWithTag("lightbox_next_btn").fetchSemanticsNode().boundsInRoot
        assertTrue(capsuleBounds.top > 400f, "Liquid Glass pager capsule must sit in lower dock (top=${capsuleBounds.top})")
        assertTrue(
            kotlin.math.abs(capsuleBounds.top - actionBounds.top) < 8f,
            "Pager and action capsules must sit on the same horizontal row (pagerTop=${capsuleBounds.top}, actionTop=${actionBounds.top})"
        )
        assertTrue(
            capsuleBounds.right < actionBounds.left,
            "Pager capsule must sit to the left of action capsule (pagerRight=${capsuleBounds.right}, actionLeft=${actionBounds.left})"
        )
        assertTrue(prevBounds.right < nextBounds.left, "Prev button must sit left of Next button inside capsule")
        onNodeWithTag("lightbox_prev_btn").assertIsNotEnabled()
        onNodeWithTag("lightbox_next_btn").assertIsEnabled()

        onNodeWithTag("lightbox_next_btn").performClick()
        waitUntil(timeoutMillis = 3000) {
            onAllNodesWithText("2 / 3").fetchSemanticsNodes().isNotEmpty()
        }
        onNodeWithTag("lightbox_prev_btn").assertIsEnabled()
        onNodeWithTag("lightbox_horizontal_pager").performTouchInput { swipeLeft() }
        waitUntil(timeoutMillis = 3000) {
            onAllNodesWithText("3 / 3").fetchSemanticsNodes().isNotEmpty()
        }
        onNodeWithTag("lightbox_next_btn").assertIsNotEnabled()
        onNodeWithTag("lightbox_horizontal_pager").performTouchInput { swipeRight() }
        waitUntil(timeoutMillis = 3000) {
            onAllNodesWithText("2 / 3").fetchSemanticsNodes().isNotEmpty()
        }
        onNodeWithTag("lightbox_prev_btn").performClick()
        waitUntil(timeoutMillis = 3000) {
            onAllNodesWithText("1 / 3").fetchSemanticsNodes().isNotEmpty()
        }
    }
}
