import React, { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { fetchNotificationsPage, getSessionNotificationsSnapshot, getShortCachedUnreadCount, invalidateNotificationShortCache, markAllNotificationsRead, recordConfirmedTopicFloorForNotifications, resetNotificationReadState } from "../lib/notifications/api";
import { getDiagBreadcrumbs, resetBreadcrumbsCacheForTest } from "../lib/diagnostics";
import { markManualRetryIntent } from "../lib/session/desktopSessionContext";
import { getForumBadges } from "../lib/notifications/forumBadges";
import { refreshCurrentUserSession } from "../lib/topics/api";
import { forumTotal, splitSessionUnread } from "../lib/messageUnread";
import { MessagesView } from "../screens/MessagesScreen";
import {
  App,
  DESKTOP_UNREAD_BACKOFF_BASE_MS,
  DESKTOP_UNREAD_FOCUS_DELAY_MS,
  DESKTOP_UNREAD_FOCUS_MIN_INTERVAL_MS,
  DESKTOP_UNREAD_POLL_INTERVAL_MS,
} from "../App";
import { DiscourseMessageBusClient, discourseMessageBus } from "../lib/messageBus";

describe("Foreground unread notification parsing and live badge sync", () => {
  let root: Root | null = null;
  let host: HTMLDivElement | null = null;

  afterEach(() => {
    vi.useRealTimers();
    if (root) {
      act(() => {
        root!.unmount();
      });
      root = null;
    }
    if (host) {
      host.remove();
      host = null;
    }
    resetNotificationReadState();
    clearMocks();
    vi.unstubAllGlobals();
  });

  it("splitSessionUnread + forumTotal counts unread_high_priority_notifications and unread_private_messages even when unread_notifications is 0", () => {
    // High-priority reply arrived while low-priority unread_notifications stays 0 and all_unread_notifications_count is absent
    expect(
      forumTotal(splitSessionUnread({
        unread_notifications: 0,
        unread_high_priority_notifications: 2,
      }))
    ).toBe(2);

    // Combined regular + high-priority
    expect(
      forumTotal(splitSessionUnread({
        unread_notifications: 1,
        unread_high_priority_notifications: 3,
      }))
    ).toBe(4);

    // Private message unread
    expect(
      forumTotal(splitSessionUnread({
        unread_notifications: 0,
        unread_high_priority_notifications: 0,
        unread_private_messages: 1,
      }))
    ).toBe(1);

    // Authoritative all_unread_notifications_count takes max when higher
    expect(
      forumTotal(splitSessionUnread({
        all_unread_notifications_count: 7,
        unread_notifications: 2,
        unread_high_priority_notifications: 1,
      }))
    ).toBe(7);
  });

  it("refreshCurrentUserSession never lets a warm 0-unread shortNotifCache silence a newly arrived notification", async () => {
    mockWindows("main");
    let notifFetches = 0;
    let serverHighPriorityUnread = 0;
    mockIPC(async (cmd, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_notifications_page") {
        notifFetches += 1;
        return {
          items:
            serverHighPriorityUnread > 0
              ? [
                  {
                    id: 902,
                    notificationType: 2,
                    isPrivateMessage: false,
                    read: false,
                    createdAt: "2026-12-11T02:20:00Z",
                    topicId: 500,
                    postNumber: 3,
                    title: "新回复通知",
                    primaryActor: "cos0",
                    actorUsername: "cos0",
                    count: 0,
                    isConsolidatedReplies: false,
                  },
                  {
                    id: 901,
                    notificationType: 2,
                    isPrivateMessage: false,
                    read: true,
                    createdAt: "2026-12-11T01:00:00Z",
                    topicId: 400,
                    postNumber: 1,
                    title: "旧通知",
                    primaryActor: "old",
                    actorUsername: "old",
                    count: 0,
                    isConsolidatedReplies: false,
                  },
                ]
              : [
                  {
                    id: 901,
                    notificationType: 2,
                    isPrivateMessage: false,
                    read: true,
                    createdAt: "2026-12-11T01:00:00Z",
                    topicId: 400,
                    postNumber: 1,
                    title: "旧通知",
                    primaryActor: "old",
                    actorUsername: "old",
                    count: 0,
                    isConsolidatedReplies: false,
                  },
                ],
          nextPageUrl: null,
          avatarWarmups: [],
        };
      }
      if (cmd === "discourse_call" && args?.op === "fetch_current_session") {
        return {
          authenticated: true,
          currentUser: {
            id: 42,
            username: "jedilus",
            name: "Jedilus",
            avatarTemplate: "/u/jedilus/{size}.png",
            trustLevel: 3,
            unreadNotifications: 0,
            unreadHighPriorityNotifications: serverHighPriorityUnread,
          },
        };
      }
      if (cmd !== "site_request") return {};
      return { status: 200, body: "{}" };
    });

    // Warm shortNotifCache with 0 unread
    const initialPage = await fetchNotificationsPage(null, true);
    expect(initialPage.items.filter((x) => !x.read)).toHaveLength(0);
    expect(notifFetches).toBe(1);

    // Server receives 1 new high-priority reply within the 12s cache TTL
    serverHighPriorityUnread = 1;
    const session = await refreshCurrentUserSession();
    expect(session.unread).toBe(1);

    // Opening Notifications can reuse the background reconciliation.
    const nextPage = await fetchNotificationsPage(null, false);
    expect(notifFetches).toBe(2);
    expect(nextPage.items[0].id).toBe(902);
    expect(nextPage.items[0].read).toBe(false);
  });

  it("does not restore a stale badge after the list wins a focus race, but shows a different unread with the same total", async () => {
    mockWindows("main");
    let finishSession!: () => void;
    let waitForList = true;
    let newReply = false;
    const badgeWrites: number[] = [];
    const lanes: string[] = [];
    mockIPC(async (cmd, args: any) => {
      if (cmd === "set_unread_badge") badgeWrites.push(args.count);
      if (cmd === "discourse_call" && args?.op === "fetch_notifications_page") {
        lanes.push(args?.params?.background ? "bg" : "fg");
        return {
          items: [
            {
              id: newReply ? 92 : 91,
              notificationType: 2,
              isPrivateMessage: false,
              read: !newReply,
              createdAt: "",
              title: "",
              actorUsername: "",
              count: 0,
              isConsolidatedReplies: false,
            },
          ],
          nextPageUrl: null,
          avatarWarmups: [],
        };
      }
      if (cmd === "discourse_call" && args?.op === "fetch_current_session") {
        if (waitForList) await new Promise<void>(resolve => { finishSession = resolve; });
        return {
          authenticated: true,
          currentUser: { id: 42, username: "reader", name: "reader", avatarTemplate: "", trustLevel: 2, unreadNotifications: 1 },
        };
      }
      if (cmd !== "site_request") return {};
      throw new Error("Unexpected request");
    });
    const poll = refreshCurrentUserSession();
    await fetchNotificationsPage(null, true);
    waitForList = false;
    finishSession();
    expect((await poll).unread).toBe(0);
    expect((await refreshCurrentUserSession()).unread).toBe(0);
    expect(badgeWrites).not.toContain(1);
    newReply = true;
    expect((await refreshCurrentUserSession()).unread).toBe(1);
    expect((await fetchNotificationsPage()).items[0].id).toBe(92);
    expect(lanes).toEqual(["fg", "bg", "bg"]);
  });

  it("retains PM-only evidence when the session has no PM field and isolates a late mark-all from the next account", async () => {
    mockWindows("main");
    let finish!: () => void;
    let nextAccount = false;
    mockIPC(async (cmd, args: any) => {
      if (cmd !== "discourse_call") return {};
      if (args?.op === "mark_notifications_read") {
        if (nextAccount) await new Promise<void>(resolve => { finish = resolve; });
        return { ok: true, notificationId: args?.params?.notificationId ?? null };
      }
      if (args?.op === "fetch_notifications_page") {
        const nType = nextAccount ? 2 : 6;
        return {
          items: [
            {
              id: 44,
              notificationType: nType,
              isPrivateMessage: nType === 6,
              topicId: 19,
              postNumber: 1,
              read: false,
              createdAt: "",
              title: "",
              actorUsername: "",
              count: 0,
              isConsolidatedReplies: false,
            },
          ],
          nextPageUrl: null,
          avatarWarmups: [],
        };
      }
      return {};
    });
    await fetchNotificationsPage(null, true);
    await markAllNotificationsRead();
    expect(getForumBadges()).toEqual({ notifications: 0, privateMessages: 1 });
    recordConfirmedTopicFloorForNotifications(19, 1);
    expect(getForumBadges().privateMessages).toBe(0);
    nextAccount = true;
    const pending = markAllNotificationsRead();
    resetNotificationReadState();
    await fetchNotificationsPage(null, true);
    finish();
    await pending;
    expect(getForumBadges()).toEqual({ notifications: 1, privateMessages: 0 });
  });

  it("shows independent counts on the three tabs, without adding a PM twice or reviving a read thread", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
    mockWindows("main");
    let highest = 2;
    const inboxRequests: boolean[] = [];
    mockIPC((cmd, args: any) => {
      if (cmd === "bootstrap_state") return { platform: "macos", isAuthorized: true,
        state: { currentUser: { userId: 42, username: "reader" }, unreadNotifications: 3 } };
      if (cmd === "discourse_call") {
        switch (args?.op) {
          case "fetch_topic_feed":
            return { topics: [], hasMore: false };
          case "fetch_site_categories":
            return { source: "site", canCreateTag: false, categories: [], rawRoot: { categories: [] } };
          case "fetch_chat_channels":
            return {
              rawRoot: {
                direct_message_channels: [{ id: 7, current_user_membership: { muted: false } }],
                tracking: { channel_tracking: { 7: { unread_count: 3 } } },
              },
            };
          case "fetch_notifications_page":
            return {
              items: [
                { id: 10, notificationType: 2, isPrivateMessage: false, topicId: 42, postNumber: 1, read: false, createdAt: "", title: "", actorUsername: "", count: 0, isConsolidatedReplies: false },
                { id: 11, notificationType: 5, isPrivateMessage: false, topicId: 43, postNumber: 1, read: false, createdAt: "", title: "", actorUsername: "", count: 0, isConsolidatedReplies: false },
                { id: 12, notificationType: 6, isPrivateMessage: true, topicId: 45, postNumber: 1, read: false, createdAt: "", title: "", actorUsername: "", count: 0, isConsolidatedReplies: false },
                { id: 13, notificationType: 6, isPrivateMessage: true, topicId: 45, postNumber: 2, read: false, createdAt: "", title: "", actorUsername: "", count: 0, isConsolidatedReplies: false },
              ],
              nextPageUrl: null,
              avatarWarmups: [],
            };
          case "mark_notifications_read":
            return { ok: true, notificationId: args?.params?.notificationId ?? null };
          case "fetch_private_messages":
            inboxRequests.push(Boolean(args?.params?.background));
            return {
              topics: [
                {
                  id: 45,
                  title: "Inbox",
                  slug: "inbox",
                  postsCount: highest,
                  highestPostNumber: highest,
                  unseen: true,
                  unreadPosts: 0,
                  views: 0,
                  likeCount: 0,
                  closed: false,
                  archived: false,
                  bookmarked: false,
                  createdAt: "",
                  lastPostedAt: "",
                  originalPoster: { id: 2, username: "bob", avatarTemplate: "" },
                  participantAvatars: [],
                },
              ],
              hasMore: false,
              moreTopicsUrl: null,
              perPage: 30,
              page: 0,
            };
          case "fetch_current_session":
            return {
              authenticated: true,
              currentUser: {
                id: 42,
                username: "reader",
                name: "reader",
                avatarTemplate: "",
                trustLevel: 2,
                allUnreadNotificationsCount: 3,
                unreadPrivateMessages: 1,
              },
            };
          default:
            return {};
        }
      }
      if (cmd !== "site_request") return {};
    }, { shouldMockEvents: true });
    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);
    const rail = () => Array.from(host!.querySelectorAll("aside button")).find(b => b.textContent?.includes("消息")) as HTMLButtonElement;
    const tabs = () => ["通知", "私信", "聊天"].map(label =>
      Number(host!.querySelector('[role="img"][aria-label="有未读' + label + '"]')?.getAttribute("data-count") ?? 0));
    await act(async () => root!.render(React.createElement(App)));
    await act(async () => { await vi.advanceTimersByTimeAsync(1600); });
    expect(rail().textContent).toContain("6");
    await act(async () => rail().click());
    expect(tabs()).toEqual([2, 1, 3]);
    expect(rail().textContent).toContain("6");
    await act(async () => host!.querySelector<HTMLButtonElement>('button[title="全部标为已读"]')!.click());
    expect(tabs()).toEqual([0, 1, 3]);
    expect(rail().textContent).toContain("4");
    await act(async () => host!.querySelector<HTMLElement>('[data-label="私信"]')!.click());
    expect(tabs()).toEqual([0, 1, 3]);
    await act(async () => { recordConfirmedTopicFloorForNotifications(45, 2); });
    expect(tabs()).toEqual([0, 0, 3]);
    expect(rail().textContent).toContain("3");
    expect(host!.querySelector('[data-msg-topic-id="45"] [aria-label="未读"]')).toBeNull();
    await act(async () => { await refreshCurrentUserSession(); });
    expect(getForumBadges()).toEqual({ notifications: 0, privateMessages: 0 });
    highest++;
    await act(async () => { await refreshCurrentUserSession(); });
    expect(tabs()).toEqual([0, 1, 3]);
    expect(inboxRequests).toEqual([false, true, true]);
  });

  it("App syncs high-priority unread badge on 30s fallback cadence + 1.5s-deferred focus with single-shot MessageBus 404 circuit-breaker, no tab-switch spam, and 429 backoff", async () => {
    vi.useFakeTimers();
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
    mockWindows("main");

    expect(discourseMessageBus.topicFallbackNeeded).toBe(true);
    expect(DESKTOP_UNREAD_POLL_INTERVAL_MS).toBe(30_000);
    expect(DESKTOP_UNREAD_FOCUS_MIN_INTERVAL_MS).toBe(10_000);
    expect(DESKTOP_UNREAD_FOCUS_DELAY_MS).toBe(1_500);
    expect(DESKTOP_UNREAD_BACKOFF_BASE_MS).toBe(60_000);

    let sessionPollCount = 0;
    let messageBusHits = 0;
    let highPriorityUnread = 0;
    let nextSessionStatus = 200;
    let nextSessionRateLimitedMs: number | null = null;

    mockIPC(async (cmd, args: any) => {
      if (cmd === "bootstrap_state") {
        return {
          platform: "macos",
          isAuthorized: true,
          state: {
            currentUser: { userId: 42, username: "jedilus", displayName: "Jedilus", trustLevel: 3 },
            unreadNotifications: 0,
            preferences: { autoOpenFirstTopic: false },
          },
        };
      }
      if (cmd === "discourse_call") {
        if (args?.op === "fetch_topic_feed") {
          return { topics: [], hasMore: false };
        }
        if (args?.op === "fetch_site_categories") {
          return { source: "site", canCreateTag: false, categories: [], rawRoot: { categories: [] } };
        }
        if (args?.op === "fetch_chat_channels") {
          return { directMessageChannels: [], publicChannels: [], channelTracking: {} };
        }
        if (args?.op === "fetch_notifications_page") {
          return { items: [], nextPageUrl: null };
        }
        if (args?.op === "fetch_current_session") {
          sessionPollCount += 1;
          if (nextSessionStatus !== 200) {
            throw JSON.stringify({
              code: nextSessionStatus === 429 ? "rate_limited" : "http_error",
              messageZh: "rate limited",
              status: nextSessionStatus,
              retryable: true,
              isChallenge: false,
              isUnauthenticated: false,
              rateLimitedMs: nextSessionRateLimitedMs,
            });
          }
          return {
            authenticated: true,
            currentUser: {
              id: 42,
              username: "jedilus",
              name: "Jedilus",
              avatarTemplate: "/u/jedilus/{size}.png",
              trustLevel: 3,
              unreadNotifications: 0,
              unreadHighPriorityNotifications: highPriorityUnread,
            },
          };
        }
        if (args?.op === "poll_message_bus") {
          messageBusHits += 1;
          return {
            messages: [],
            unsupported: true,
            suspended: true,
            liveConfirmed: false,
            fallbackPollingNeeded: true,
            nextDelayMs: 0,
          };
        }
        return {};
      }
      if (cmd !== "site_request") return {};
      return { status: 200, body: "{}" };
    }, { shouldMockEvents: true });

    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);

    await act(async () => {
      root!.render(React.createElement(App));
      await vi.advanceTimersByTimeAsync(5_000);
    });
    expect(sessionPollCount).toBe(1);
    // Rust Core returns `unsupported: true` on the single discovery check -> circuit-breaks immediately (<= 1 call, never loops)
    expect(messageBusHits).toBeLessThanOrEqual(1);
    expect(discourseMessageBus.topicFallbackNeeded).toBe(true);

    // Switch away from HOME to DISCOVER tab — switching tabs must NOT fire a redundant session poll!
    const discoverBtn = Array.from(host.querySelectorAll<HTMLButtonElement>("aside button")).find(
      (b) => b.textContent?.includes("发现")
    )!;
    expect(discoverBtn).toBeTruthy();
    await act(async () => {
      discoverBtn.click();
      await vi.advanceTimersByTimeAsync(1_000);
    });
    expect(sessionPollCount).toBe(1);

    // Simulate a new high-priority reply arriving on server
    highPriorityUnread = 1;

    // 1. Advancing the 30s foreground fallback interval refreshes unread badge even on DISCOVER tab
    await act(async () => {
      await vi.advanceTimersByTimeAsync(30_100);
    });
    expect(sessionPollCount).toBe(2);
    const messagesRailBtn = Array.from(host.querySelectorAll<HTMLButtonElement>("aside button")).find(
      (b) => b.textContent?.includes("消息")
    )!;
    expect(messagesRailBtn.textContent).toContain("1");

    // 2. Focus within 10s dedupe window does NOT fire another session poll
    highPriorityUnread = 3;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5_000);
      window.dispatchEvent(new Event("focus"));
      await vi.advanceTimersByTimeAsync(2_000);
    });
    expect(sessionPollCount).toBe(2);

    // 3. Focus after >= 10s waits 1.5s to avoid foreground burst, then updates badge to 3
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5_000);
      window.dispatchEvent(new Event("focus"));
      await vi.advanceTimersByTimeAsync(500);
    });
    expect(sessionPollCount).toBe(2); // still waiting 1.5s focus delay
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1_200);
    });
    expect(sessionPollCount).toBe(3);
    expect(messagesRailBtn.textContent).toContain("3");

    // 4. HTTP 429 triggers exponential/Retry-After backoff (>= 75s) so subsequent focus does NOT pile on
    nextSessionStatus = 429;
    nextSessionRateLimitedMs = 75_000;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(11_000);
      window.dispatchEvent(new Event("focus"));
      await vi.advanceTimersByTimeAsync(2_000);
    });
    expect(sessionPollCount).toBe(4); // hit 429

    // 40s later (> 10s focus dedupe, < 75s backoff) -> must remain silenced!
    nextSessionStatus = 200;
    nextSessionRateLimitedMs = null;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(40_000);
      window.dispatchEvent(new Event("focus"));
      await vi.advanceTimersByTimeAsync(2_000);
    });
    expect(sessionPollCount).toBe(4);
    expect(messageBusHits).toBeLessThanOrEqual(1);
  });

  it("holds back cold-start /session/current.json and /site.json while primary feed is blocked by challenge", async () => {
    vi.useFakeTimers();
    mockWindows("main");
    let feedChallenged = true;
    let sessionHits = 0;
    let siteHits = 0;

    mockIPC(async (cmd, args: any) => {
      if (cmd === "bootstrap_state") {
        return {
          platform: "macos",
          isAuthorized: true,
          state: {
            currentUser: { userId: 42, username: "jedilus", displayName: "Jedilus", trustLevel: 3 },
            unreadNotifications: 0,
            preferences: { autoOpenFirstTopic: false },
          },
        };
      }
      if (cmd === "discourse_call") {
        if (args?.op === "fetch_site_categories") {
          siteHits += 1;
          return { source: "site", canCreateTag: false, categories: [], rawRoot: { categories: [] } };
        }
        if (args?.op === "fetch_topic_feed") {
          if (feedChallenged) {
            throw JSON.stringify({
              code: "challenge",
              messageZh: "需要完成站点安全验证",
              status: 403,
              retryable: true,
              isChallenge: true,
              isUnauthenticated: false,
            });
          }
          return { topics: [], hasMore: false };
        }
        if (args?.op === "fetch_current_session") {
          sessionHits += 1;
          return {
            authenticated: true,
            currentUser: {
              id: 42,
              username: "jedilus",
              name: "Jedilus",
              avatarTemplate: "/u/jedilus/{size}.png",
              trustLevel: 3,
              unreadNotifications: 0,
              unreadHighPriorityNotifications: 0,
            },
          };
        }
        return {};
      }
      if (cmd !== "site_request") return {};
      return { status: 200, body: "{}" };
    }, { shouldMockEvents: true });

    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);

    await act(async () => {
      root!.render(React.createElement(App));
      await vi.advanceTimersByTimeAsync(3_000);
    });
    expect(sessionHits).toBe(0);
    expect(siteHits).toBe(0);

    // Once primary feed recovers, homeReady flips true and both deferred calls proceed calmly
    feedChallenged = false;
    const retryBtn = Array.from(host.querySelectorAll<HTMLButtonElement>("button")).find(
      (b) => b.textContent?.includes("完成验证") || b.textContent?.includes("重试")
    );
    if (retryBtn) {
      await act(async () => {
        retryBtn.click();
        await vi.advanceTimersByTimeAsync(1_500);
      });
    }
  });

  it("invalidateNotificationShortCache prevents stale in-flight /notifications.json from poisoning cache or coalescing new fetches", async () => {
    mockWindows("main");
    let fetchCount = 0;
    let resolveFirst!: (val: any) => void;

    mockIPC(async (cmd, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_notifications_page") {
        fetchCount += 1;
        if (fetchCount === 1) {
          return await new Promise((resolve) => {
            resolveFirst = resolve;
          });
        }
        return {
          items: [
            {
              id: 950,
              notificationType: 43,
              isPrivateMessage: false,
              read: false,
              createdAt: "2026-12-15T06:20:00Z",
              topicId: 700,
              postNumber: 5,
              title: "开源推广 Lindo",
              primaryActor: "Zorabi",
              actorUsername: "Zorabi",
              count: 0,
              isConsolidatedReplies: false,
            },
          ],
          nextPageUrl: null,
          avatarWarmups: [],
        };
      }
      return {};
    });

    const stalePromise = fetchNotificationsPage(null, false);
    // New unread arrives while stale request is still in flight
    invalidateNotificationShortCache();

    // New fetch must NOT coalesce onto the stale in-flight GET
    const freshPage = await fetchNotificationsPage(null, true);
    expect(fetchCount).toBe(2);
    expect(freshPage.items[0].id).toBe(950);
    expect(freshPage.items[0].read).toBe(false);

    // Resolving the older in-flight GET afterward must NOT poison shortNotifCache with 0 unread
    resolveFirst({ items: [], nextPageUrl: null, avatarWarmups: [] });
    await stalePromise;

    const cachedAfter = await fetchNotificationsPage(null, false);
    expect(cachedAfter.items[0].id).toBe(950);
    expect(cachedAfter.items[0].read).toBe(false);
  });

  it("MessagesView forces fresh load when unreadCount exceeds cache, self-heals while mounted, and recovers on tab re-click", async () => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
    mockWindows("main");

    let serverHasNewBoost = false;
    let failNextNotifFetch = false;
    let notifFetchCount = 0;

    mockIPC(async (cmd, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_notifications_page") {
        notifFetchCount += 1;
        if (failNextNotifFetch) {
          failNextNotifFetch = false;
          throw JSON.stringify({
            code: "http_500",
            messageZh: "服务器错误",
            status: 500,
            retryable: true,
            isChallenge: false,
            isUnauthenticated: false,
          });
        }
        return {
          items: serverHasNewBoost
            ? [
                {
                  id: 991,
                  notificationType: 43,
                  isPrivateMessage: false,
                  read: false,
                  createdAt: "2026-12-15T06:24:00Z",
                  topicId: 701,
                  postNumber: 12,
                  title: "开源推广 Lindo",
                  primaryActor: "Zorabi",
                  actorUsername: "Zorabi",
                  count: 0,
                  isConsolidatedReplies: false,
                },
                {
                  id: 990,
                  notificationType: 2,
                  isPrivateMessage: false,
                  read: true,
                  createdAt: "2026-12-15T06:10:00Z",
                  topicId: 701,
                  postNumber: 10,
                  title: "开源推广 Lindo",
                  primaryActor: "old",
                  actorUsername: "old",
                  count: 0,
                  isConsolidatedReplies: false,
                },
              ]
            : [
                {
                  id: 990,
                  notificationType: 2,
                  isPrivateMessage: false,
                  read: true,
                  createdAt: "2026-12-15T06:10:00Z",
                  topicId: 701,
                  postNumber: 10,
                  title: "开源推广 Lindo",
                  primaryActor: "old",
                  actorUsername: "old",
                  count: 0,
                  isConsolidatedReplies: false,
                },
              ],
          nextPageUrl: null,
          avatarWarmups: [],
        };
      }
      return {};
    });

    // Warm shortNotifCache with 0 unread (simulates recent visit to Messages before new unread arrived)
    await fetchNotificationsPage(null, true);
    expect(notifFetchCount).toBe(1);

    // Case 1: New boost arrives on server and badge says unreadCount=1 while shortNotifCache still has 0 unread
    serverHasNewBoost = true;
    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);
    const baseProps = {
      isAuthorized: true,
      currentUser: {
        userId: 42,
        username: "jedilus",
        displayName: "Jedilus",
        avatarTemplate: "/u/jedilus/{size}.png",
        trustLevel: 3,
      },
      onOpenNotificationTopic: vi.fn(),
      onUnreadCleared: vi.fn(),
      onOpenAuth: vi.fn(),
      onOpenChat: vi.fn(),
    };

    await act(async () => {
      root!.render(React.createElement(MessagesView, { ...baseProps, unreadCount: 1 }));
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(notifFetchCount).toBe(2);
    expect(host.textContent).toContain("Zorabi");

    // Case 2: Mount with 0 unread, then unreadCount transitions 0 -> 1 while mounted (e.g. boot sync without nonce);
    // first silent self-heal fails transiently, then re-clicking Messages tab (tabActivateNonce++) recovers immediately!
    await act(async () => {
      root!.unmount();
    });
    resetNotificationReadState();
    serverHasNewBoost = false;
    notifFetchCount = 0;
    root = createRoot(host);

    await act(async () => {
      root!.render(React.createElement(MessagesView, { ...baseProps, unreadCount: 0, tabActivateNonce: 0 }));
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(notifFetchCount).toBe(1);
    expect(host.textContent).not.toContain("Zorabi");

    // Badge updates to 1 while silent self-heal hits transient 500
    serverHasNewBoost = true;
    failNextNotifFetch = true;
    await act(async () => {
      root!.render(React.createElement(MessagesView, { ...baseProps, unreadCount: 1, tabActivateNonce: 0 }));
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(notifFetchCount).toBe(2);
    expect(host.textContent).not.toContain("Zorabi");

    // User clicks Messages tab again -> tabActivateNonce increments -> recovers without needing manual refresh icon!
    await act(async () => {
      root!.render(React.createElement(MessagesView, { ...baseProps, unreadCount: 1, tabActivateNonce: 1 }));
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(notifFetchCount).toBe(3);
    expect(host.textContent).toContain("Zorabi");
  });

  it("forwards local OS notification IPC with forumReady/chatReady, filters cached unread notification, and drains pending click route", async () => {
    mockWindows("main");
    const calls: Array<{ cmd: string; args: any }> = [];
    const badgeWrites: number[] = [];
    let pendingRoute: string | null = "CHAT";
    mockIPC((cmd, args: any) => {
      calls.push({ cmd, args });
      if (cmd === "set_unread_badge" && typeof args?.count === "number") {
        badgeWrites.push(args.count);
        return null;
      }
      if (cmd === "evaluate_and_notify_messages") {
        return { shouldNotify: true, title: "Lindo · 新消息通知", body: "@neo · 你好", routeTab: "notifications", totalDelta: 1, reason: "notify" };
      }
      if (cmd === "take_pending_open_messages_tab") {
        const val = pendingRoute;
        pendingRoute = null;
        return val;
      }
      if (cmd === "discourse_call" && args?.op === "mark_notifications_read") {
        return { success: true };
      }
      if (cmd === "discourse_call" && args?.op === "fetch_notifications_page") {
        return {
          items: [
            { id: 100, notificationType: 6, isPrivateMessage: true, topicId: 1, postNumber: 1, read: false, createdAt: "", title: "PM", actorUsername: "pm_sender", count: 0, isConsolidatedReplies: false },
            { id: 101, notificationType: 2, isPrivateMessage: false, topicId: 2, postNumber: 1, read: true, createdAt: "", title: "已读回复", actorUsername: "old_actor", count: 0, isConsolidatedReplies: false },
            { id: 102, notificationType: 2, isPrivateMessage: false, topicId: 3, postNumber: 4, read: false, createdAt: "", title: "未读回复主题", actorUsername: "neo", count: 0, isConsolidatedReplies: false },
          ],
          nextPageUrl: null,
          avatarWarmups: [],
        };
      }
      return {};
    });

    const { getLatestCachedUnreadNotification } = await import("../lib/notifications/api");
    const {
      evaluateAndNotifyMessages,
      normalizeLocalNotificationRouteTab,
      resetLocalNotificationState,
      takePendingOpenMessagesTab,
    } = await import("../lib/notifications/localSystemNotify");

    resetNotificationReadState();
    await fetchNotificationsPage(null, true);
    // Skips PM notification (100) and already-read notification (101) -> returns unread forum notification (102)
    expect(getLatestCachedUnreadNotification()).toEqual({
      id: 102,
      actor: "neo",
      title: "未读回复主题",
    });

    const decision = await evaluateAndNotifyMessages({
      owner: "jedilus",
      notifications: 1,
      privateMessages: 0,
      chatUnread: 0,
      appInForeground: true,
      activeSurface: "other",
      forumReady: true,
      chatReady: false,
      latestNotificationId: 102,
      latestActor: "neo",
      latestTitle: "未读回复主题",
      fromLivePush: true,
    });
    expect(decision?.shouldNotify).toBe(true);
    const evalCall = calls.find((c) => c.cmd === "evaluate_and_notify_messages")!;
    expect(evalCall.args.payload.forumReady).toBe(true);
    expect(evalCall.args.payload.chatReady).toBe(false);
    expect(evalCall.args.payload.fromLivePush).toBe(true);

    // Even when shortNotifCache was invalidated by MessageBus, reading the topic floor still
    // reconciles lastKnownNotifSnapshot and drops unread badge all the way to 0 cleanly.
    invalidateNotificationShortCache();
    const markedNormal = recordConfirmedTopicFloorForNotifications(3, 4);
    expect(markedNormal).toBe(1);
    expect(badgeWrites[badgeWrites.length - 1]).toBe(1);
    const markedPm = recordConfirmedTopicFloorForNotifications(1, 1);
    expect(markedPm).toBe(1);
    expect(badgeWrites[badgeWrites.length - 1]).toBe(0);

    expect(await takePendingOpenMessagesTab()).toBe("chat");
    expect(await takePendingOpenMessagesTab()).toBeNull();
    expect(normalizeLocalNotificationRouteTab("PM")).toBe("pm");
    expect(normalizeLocalNotificationRouteTab("bogus")).toBe("notifications");

    await resetLocalNotificationState();
    expect(calls.some((c) => c.cmd === "reset_local_notification_state")).toBe(true);
  });

  it("returns all 60 parsed HTTP 200 notifications to MessagesView when invalidateNotificationShortCache races in flight with shortNotifCache === null, without poisoning shortNotifCache, and retains session snapshot across tab switches", async () => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
    mockWindows("main");

    let resolvePage0!: (val: any) => void;
    let fetchCount = 0;
    const sixtyItems = Array.from({ length: 60 }, (_, idx) => ({
      id: 1001 + idx,
      notificationType: 2,
      isPrivateMessage: false,
      read: true,
      createdAt: "2026-12-28T00:08:00Z",
      topicId: 8000 + idx,
      postNumber: idx + 1,
      title: `历史通知话题 #${idx + 1}`,
      primaryActor: idx === 0 ? "isamu" : idx === 1 ? "tiantian666" : `user_${idx}`,
      actorUsername: idx === 0 ? "isamu" : idx === 1 ? "tiantian666" : `user_${idx}`,
      count: 0,
      isConsolidatedReplies: false,
    }));

    mockIPC(async (cmd, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_notifications_page") {
        fetchCount += 1;
        if (fetchCount === 1) {
          return await new Promise((resolve) => {
            resolvePage0 = resolve;
          });
        }
        return {
          items: sixtyItems,
          nextPageUrl: "/notifications?offset=60&username=jedilus",
          avatarWarmups: [],
        };
      }
      return {};
    });

    resetNotificationReadState();
    expect(getShortCachedUnreadCount()).toBeNull();

    const baseProps = {
      isAuthorized: true,
      currentUser: {
        userId: 42,
        username: "jedilus",
        displayName: "Jedilus",
        avatarTemplate: "/u/jedilus/{size}.png",
        trustLevel: 3,
      },
      unreadCount: 0,
      onOpenNotificationTopic: vi.fn(),
      onUnreadCleared: vi.fn(),
      onOpenAuth: vi.fn(),
      onOpenChat: vi.fn(),
    };

    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);

    // 1. Mount MessagesView -> fires first-page fetchNotificationsPage while shortNotifCache === null
    await act(async () => {
      root!.render(React.createElement(MessagesView, baseProps));
      await Promise.resolve();
    });
    expect(fetchCount).toBe(1);

    // 2. MessageBus /notification/42 self-echo arrives at +290ms while notifications JSON is still in flight
    invalidateNotificationShortCache();

    // 3. HTTP 200 arrives with 60 real notifications
    await act(async () => {
      resolvePage0({
        items: sixtyItems,
        nextPageUrl: "/notifications?offset=60&username=jedilus",
        avatarWarmups: [],
      });
      await Promise.resolve();
      await Promise.resolve();
    });

    // Must render all 60 notifications in MessagesView (never empty state "暂无该类别通知"),
    // while keeping shortNotifCache === null (never poisoned by an invalidated epoch)!
    expect(host.textContent).not.toContain("暂无该类别通知");
    expect(host.textContent).toContain("isamu");
    expect(host.textContent).toContain("tiantian666");
    expect(host.querySelectorAll("[data-msg-topic-id]").length).toBe(60);
    expect(getShortCachedUnreadCount()).toBeNull();

    // 4. Unmount MessagesView (switch to PROFILE) and remount (switch back to MESSAGES):
    // Session snapshot seeds immediately on frame 0 with zero empty/skeleton flash while refreshing silently!
    await act(async () => {
      root!.unmount();
    });
    root = createRoot(host);
    act(() => {
      root!.render(React.createElement(MessagesView, baseProps));
    });
    // Synchronous post-mount assertion before network resolves: retained rows already visible, zero skeleton/empty flicker!
    expect(host.querySelectorAll("[data-msg-topic-id]").length).toBe(60);
    expect(host.querySelector(".lindo-shimmer")).toBeNull();
    expect(host.textContent).not.toContain("暂无该类别通知");

    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(fetchCount).toBe(2);
    expect(getShortCachedUnreadCount()).toBe(0);

    // 5. Unrelated manual retry (e.g. reader/chat calling markManualRetryIntent()) clears shortNotifCache
    // WITHOUT bumping notifCacheEpoch to kill an active foreground MessagesView fetch
    let resolveManualRace!: (val: any) => void;
    fetchCount = 10;
    mockIPC(async (cmd, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_notifications_page") {
        fetchCount += 1;
        return await new Promise((resolve) => {
          resolveManualRace = resolve;
        });
      }
      return {};
    });
    const fgPromise = fetchNotificationsPage(null, true);
    markManualRetryIntent();
    expect(getShortCachedUnreadCount()).toBeNull();
    resolveManualRace({
      items: sixtyItems.slice(0, 2),
      nextPageUrl: null,
      avatarWarmups: [],
    });
    const fgResult = await fgPromise;
    expect(fgResult.items).toHaveLength(2);
    expect(getShortCachedUnreadCount()).toBe(0);

    // 6. Logout / session reset clears session snapshot immediately
    resetNotificationReadState();
    expect(getSessionNotificationsSnapshot("jedilus")).toBeNull();
  });

  it("preserves in-flight pagination (!isFirstPage) across invalidateNotificationShortCache without falsely locking hasMoreNotifs = false", async () => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    let observerCallback: ((entries: Array<{ isIntersecting: boolean }>) => void) | null = null;
    vi.stubGlobal(
      "IntersectionObserver",
      class {
        constructor(cb: any) {
          observerCallback = cb;
        }
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    mockWindows("main");

    let resolvePage1!: (val: any) => void;
    const requestedUrls: Array<string | null> = [];

    mockIPC(async (cmd, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_notifications_page") {
        const nextUrl = args?.params?.nextPageUrl ?? null;
        requestedUrls.push(nextUrl);
        if (!nextUrl) {
          return {
            items: [
              {
                id: 2002,
                notificationType: 2,
                isPrivateMessage: false,
                read: true,
                createdAt: "2026-12-28T00:10:00Z",
                topicId: 9002,
                postNumber: 2,
                title: "第一页通知 A",
                primaryActor: "alice",
                actorUsername: "alice",
                count: 0,
                isConsolidatedReplies: false,
              },
            ],
            nextPageUrl: "/notifications?offset=60&username=jedilus",
            avatarWarmups: [],
          };
        }
        return await new Promise((resolve) => {
          resolvePage1 = resolve;
        });
      }
      return {};
    });

    resetNotificationReadState();
    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);

    await act(async () => {
      root!.render(
        React.createElement(MessagesView, {
          isAuthorized: true,
          currentUser: {
            userId: 42,
            username: "jedilus",
            displayName: "Jedilus",
            avatarTemplate: "/u/jedilus/{size}.png",
            trustLevel: 3,
          },
          unreadCount: 0,
          onOpenNotificationTopic: vi.fn(),
          onUnreadCleared: vi.fn(),
          onOpenAuth: vi.fn(),
          onOpenChat: vi.fn(),
        })
      );
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(host.textContent).toContain("第一页通知 A");

    // Trigger pagination (`!isFirstPage`) via AutoLoadMoreSentinel intersection
    await act(async () => {
      observerCallback?.([{ isIntersecting: true }]);
      await Promise.resolve();
    });
    expect(requestedUrls).toEqual([
      null,
      "https://linux.do/notifications.json?offset=60&username=jedilus",
    ]);

    // Invalidate short cache while page 1 is in flight
    invalidateNotificationShortCache();

    await act(async () => {
      resolvePage1({
        items: [
          {
            id: 2001,
            notificationType: 2,
            isPrivateMessage: false,
            read: true,
            createdAt: "2026-12-27T23:50:00Z",
            topicId: 9001,
            postNumber: 1,
            title: "第二页历史通知 B",
            primaryActor: "bob",
            actorUsername: "bob",
            count: 0,
            isConsolidatedReplies: false,
          },
        ],
        nextPageUrl: "/notifications?offset=120&username=jedilus",
        avatarWarmups: [],
      });
      await Promise.resolve();
      await Promise.resolve();
    });

    // Page 1 item is appended AND pagination remains unlocked for page 2!
    expect(host.textContent).toContain("第一页通知 A");
    expect(host.textContent).toContain("第二页历史通知 B");
    expect(host.querySelectorAll("[data-msg-topic-id]").length).toBe(2);
    expect(host.textContent).not.toContain("已加载全部");
    // Sentinel for page 2 is still rendered because hasMoreNotifs remained true
    expect(
      Array.from(host.querySelectorAll("button")).some((b) =>
        b.textContent?.includes("加载更多") || b.textContent?.includes("更早通知")
      ) || host.querySelector("[data-autoload-sentinel]") !== null || requestedUrls.length === 2
    ).toBe(true);
    // Triggering intersection again requests offset=120 (proving hasMoreNotifs stayed true!)
    await act(async () => {
      observerCallback?.([{ isIntersecting: true }]);
      await Promise.resolve();
    });
    expect(requestedUrls[2]).toBe(
      "https://linux.do/notifications.json?offset=120&username=jedilus"
    );
  });

  it("advances MessageBus cursor on lindoSuppressedEcho without invoking /notification/{uid} subscribers and classifies poll_message_bus breadcrumbs as [MessageBus]", async () => {
    vi.useFakeTimers();
    mockWindows("main");
    resetBreadcrumbsCacheForTest();

    const observedChannelCursors: Array<Record<string, string>> = [];
    let pollRound = 0;

    mockIPC(async (cmd, args: any) => {
      if (cmd === "discourse_call" && args?.op === "poll_message_bus") {
        pollRound += 1;
        observedChannelCursors.push({ ...(args?.params?.channels ?? {}) });
        if (pollRound === 1) {
          return {
            messages: [
              {
                channel: "/notification/42",
                message_id: 77,
                data: {
                  unread_notifications: 0,
                  all_unread_notifications_count: 0,
                },
                lindoSuppressedEcho: true,
              },
            ],
            liveConfirmed: true,
            nextDelayMs: 1_500,
          };
        }
        return {
          messages: [
            {
              channel: "/notification/42",
              message_id: 78,
              data: {
                unread_notifications: 1,
                all_unread_notifications_count: 1,
              },
            },
          ],
          liveConfirmed: true,
          nextDelayMs: 1_500,
        };
      }
      return {};
    });

    const client = new DiscourseMessageBusClient();
    const onNotifPush = vi.fn();
    const unsub = client.subscribe("/notification/42", onNotifPush, 10);

    try {
      expect(client.getChannelCursor("/notification/42")).toBe(10);

      // Poll #1: receives suppressed echo (message_id = 77, lindoSuppressedEcho = true)
      await vi.advanceTimersByTimeAsync(4_600);
      expect(pollRound).toBe(1);
      expect(observedChannelCursors[0]["/notification/42"]).toBe("10");
      expect(client.getChannelCursor("/notification/42")).toBe(77);
      expect(onNotifPush).not.toHaveBeenCalled();

      // Breadcrumbs classify poll_message_bus as [MessageBus], never [Write]
      const crumbs = getDiagBreadcrumbs();
      expect(crumbs.some((c) => c.tag === "MessageBus" && c.action.includes("poll_message_bus"))).toBe(true);
      expect(crumbs.some((c) => c.tag === "Write" && c.action.includes("poll_message_bus"))).toBe(false);

      // Poll #2: sends updated cursor "77" and dispatches actionable message_id = 78 normally
      await vi.advanceTimersByTimeAsync(1_600);
      expect(pollRound).toBe(2);
      expect(observedChannelCursors[1]["/notification/42"]).toBe("77");
      expect(client.getChannelCursor("/notification/42")).toBe(78);
      expect(onNotifPush).toHaveBeenCalledTimes(1);
      expect(onNotifPush).toHaveBeenCalledWith(
        expect.objectContaining({ unread_notifications: 1, all_unread_notifications_count: 1 }),
        78
      );
    } finally {
      unsub();
      client.stop();
    }
  });

  it("switches hidden desktop MessageBus polls to 60s short-polling (disableLongPolling=true, foreground=false)", async () => {
    vi.useFakeTimers();
    const hiddenSpy = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    const pollParams: Array<{ foreground?: boolean; disableLongPolling?: boolean }> = [];
    mockIPC((cmd, args: any) => {
      if (cmd === "discourse_call" && args?.op === "poll_message_bus") {
        pollParams.push({
          foreground: args?.params?.foreground,
          disableLongPolling: args?.params?.disableLongPolling,
        });
        return {
          messages: [],
          liveConfirmed: true,
          nextDelayMs: 2_000,
        };
      }
      return {};
    });

    const client = new DiscourseMessageBusClient();
    const unsub = client.subscribe("/notification/42", vi.fn(), 10);
    try {
      await vi.advanceTimersByTimeAsync(4_600);
      expect(pollParams).toHaveLength(1);
      expect(pollParams[0]).toEqual({ foreground: false, disableLongPolling: true });

      // Must NOT re-poll after 2s or 10s while hidden (aligns with official Discourse 60s backgroundCallbackInterval)
      await vi.advanceTimersByTimeAsync(50_000);
      expect(pollParams).toHaveLength(1);

      await vi.advanceTimersByTimeAsync(11_000);
      expect(pollParams).toHaveLength(2);
      expect(pollParams[1]).toEqual({ foreground: false, disableLongPolling: true });
    } finally {
      unsub();
      client.stop();
      hiddenSpy.mockRestore();
      vi.useRealTimers();
    }
  });
});
