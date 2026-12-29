import React, { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  GrantedBadge,
  NotificationItem,
  UserPreferences,
  UserProfile,
} from "../lib/types";

const invokeMock = vi.fn();
const openUrlMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: any[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: vi.fn().mockResolvedValue(() => {}),
  }),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    startDragging: vi.fn(),
    toggleMaximize: vi.fn(),
  }),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: (...args: any[]) => openUrlMock(...args),
}));

import { clearLocalCachesInRust } from "../lib/bootstrap";
import { fetchChatHistory } from "../lib/chat/api";
import { channelRows } from "../lib/communityTools";
import { publishForumBadges, subscribeForumBadges } from "../lib/notifications/forumBadges";
import { fetchUserBadges, readCachedUserBadges } from "../lib/topics/api";
import { ProfileSettingsView } from "../screens/ProfileScreen";
import { ProfileWorkbenchPane } from "../components/ProfileWorkbench";
import { ExpandableSetting } from "../screens/profile/ProfileSettingPrimitives";
import { ToggleSettingRow } from "../screens/SettingsScreen";
import { NavigationOrderSettings } from "../components/NavigationOrderSettings";
import {
  ProfileBadgesTwoRow,
  pickTwoRowBadges,
  splitTwoRowBadgesWithPeek,
} from "../screens/profile/ProfileBadgesTwoRow";
import { PublicUserCardModal } from "../screens/UserAndMediaModals";
import { ExternalLinkSafetyModal, SiteBadgesModal } from "../screens/UpdateNotice";
import { classifyNotificationCategory, notificationFallbackVerb, resolveNotificationCornerIcon } from "../screens/sharedUi";
import { LinDoIcons } from "../components/LinDoIcons";

(globalThis as any).IS_REACT_ACT_ENVIRONMENT = true;

let activeRoot: Root | null = null;
let activeContainer: HTMLDivElement | null = null;

function unmountActive(): void {
  if (activeRoot) {
    act(() => {
      activeRoot!.unmount();
    });
    activeRoot = null;
  }
  if (activeContainer) {
    activeContainer.remove();
    activeContainer = null;
  }
}

function mountElement(node: React.ReactElement): HTMLDivElement {
  unmountActive();
  activeContainer = document.createElement("div");
  document.body.appendChild(activeContainer);
  activeRoot = createRoot(activeContainer);
  act(() => {
    activeRoot!.render(node);
  });
  return activeContainer;
}

async function flushPromises(ticks = 6): Promise<void> {
  for (let i = 0; i < ticks; i += 1) {
    await act(async () => {
      await Promise.resolve();
    });
  }
}

function findButtonByText(container: HTMLElement, text: string): HTMLButtonElement | undefined {
  return Array.from(container.querySelectorAll("button")).find((btn) =>
    (btn.textContent || "").includes(text)
  );
}

function jsonResponse(body: any, status = 200) {
  return {
    status,
    body: JSON.stringify(body),
    isChallenge: false,
    isUnauthenticated: false,
  };
}

const DEFAULT_PREFS: UserPreferences = {
  appearance: "dark",
  themeOption: "gold",
  fontScale: 1.0,
  splitFraction: 0.42,
  compactFeed: false,
  defaultSearchExpanded: false,
  enableAnimations: true,
  echRoutingMode: "smart_auto",
};

const CURRENT_USER: UserProfile = {
  userId: 101,
  username: "lucas",
  displayName: "Lucas",
  avatarTemplate: "/user_avatar/linux.do/lucas/{size}/1.png",
  trustLevel: 3,
  userTitle: "社区贡献者",
};

beforeEach(() => {
  invokeMock.mockReset();
  openUrlMock.mockReset();
  localStorage.clear();
});

afterEach(() => {
  if (activeRoot) {
    act(() => {
      activeRoot!.unmount();
    });
    activeRoot = null;
  }
  if (activeContainer) {
    activeContainer.remove();
    activeContainer = null;
  }
});

describe("P1-1: Notification Type 38 & DiscourseNotificationKind classifier alignment", () => {
  it("classifies type 38 (FOLLOWING_REPLIED) & type 3 (QUOTED) as REPLY, never Boost/Reaction", () => {
    expect(classifyNotificationCategory({ notificationType: 38 })).toBe("REPLY");
    expect(classifyNotificationCategory({ notificationType: 802 })).toBe("REPLY");
    expect(classifyNotificationCategory({ notificationType: 3 })).toBe("REPLY");
    expect(classifyNotificationCategory({ notificationType: 11 })).toBe("REPLY");
    expect(
      classifyNotificationCategory({ notificationType: 5, isConsolidatedReplies: true })
    ).toBe("REPLY");

    expect(notificationFallbackVerb(38)).toBe("发表了新回复");
    expect(notificationFallbackVerb(802)).toBe("发表了新回复");
    expect(notificationFallbackVerb(40)).toBe("给你的帖子发了短评");
    expect(notificationFallbackVerb(43)).toBe("给你的帖子发了短评");
    expect(notificationFallbackVerb(803)).toBe("给你的帖子发了短评");

    const n38: NotificationItem = {
      id: 1,
      notificationType: 38,
      read: false,
      createdAt: "2026-11-26T00:00:00Z",
      actorUsername: "alice",
      title: "某话题",
      excerpt: "",
    };
    const icon38 = resolveNotificationCornerIcon(n38) as React.ReactElement;
    expect(icon38.type).toBe(LinDoIcons.Reply);
    expect(icon38.type).not.toBe(LinDoIcons.BoostRocket);

    const n43: NotificationItem = { ...n38, id: 2, notificationType: 43 };
    const icon43 = resolveNotificationCornerIcon(n43) as React.ReactElement;
    expect(icon43.type).toBe(LinDoIcons.BoostRocket);
  });

  it("aligns SYSTEM, REACTION, MENTION buckets and extended verbs 1:1 with Android", () => {
    for (const t of [17, 37, 801, 24, 27, 34, 12, 36, 800]) {
      expect(classifyNotificationCategory({ notificationType: t })).toBe("SYSTEM");
    }
    for (const t of [5, 19, 25, 39, 40, 43, 803, 900]) {
      expect(classifyNotificationCategory({ notificationType: t })).toBe("REACTION");
    }
    for (const t of [1, 15, 29, 32, 33]) {
      expect(classifyNotificationCategory({ notificationType: t })).toBe("MENTION");
    }

    expect(notificationFallbackVerb(11)).toBe("关联了你的帖子");
    expect(notificationFallbackVerb(17)).toBe("发布了新话题");
    expect(notificationFallbackVerb(37)).toBe("发布了新话题");
    expect(notificationFallbackVerb(801)).toBe("发布了新话题");
    expect(notificationFallbackVerb(24)).toBe("书签提醒");
    expect(notificationFallbackVerb(27)).toBe("活动提醒");
    expect(notificationFallbackVerb(34)).toBe("分配了任务给你");
    expect(notificationFallbackVerb(39)).toBe("赞同了你的帖子");
    expect(notificationFallbackVerb(900)).toBe("赞同了你的帖子");
  });
});

describe("SiteBadgesModal typed GrantedBadge rendering and inspection", () => {
  it("renders Rust-typed site badges with grant counts and passes camelCase GrantedBadge to onInspectBadge", async () => {
    const typedBadges = [
      {
        id: 77,
        name: "金徽章测试",
        description: "累计获得 50 次精选赞同",
        longDescription: "完整长说明：社区杰出贡献",
        badgeTypeId: 1,
        icon: "fa-certificate",
        imageUrl: "/uploads/badge_gold.png",
        grantCount: 1520,
        allowTitle: true,
        slug: "gold-tester",
        isEarned: false,
      },
    ];

    invokeMock.mockImplementation(async (cmd: string, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_all_site_badges") {
        return { badges: typedBadges, rawBadges: [] };
      }
      return jsonResponse({});
    });

    const onInspectBadge = vi.fn();
    const el = mountElement(
      React.createElement(SiteBadgesModal, {
        onInspectBadge,
        onClose: vi.fn(),
      })
    );
    await flushPromises();

    expect(el.textContent).toContain("金徽章测试");
    expect(el.textContent).toContain("1.5k 人已获得");

    const badgeBtn = findButtonByText(el, "金徽章测试");
    expect(badgeBtn).toBeTruthy();
    act(() => {
      badgeBtn!.click();
    });

    expect(onInspectBadge).toHaveBeenCalledTimes(1);
    const passed: GrantedBadge = onInspectBadge.mock.calls[0][0];
    expect(passed.badgeTypeId).toBe(1);
    expect(passed.grantCount).toBe(1520);
    expect(passed.imageUrl).toBe("/uploads/badge_gold.png");
    expect(passed.longDescription).toBe("完整长说明：社区杰出贡献");
    expect(passed.allowTitle).toBe(true);
    expect(passed.isEarned).toBe(false);
  });
});

describe("P0-2: Real clear_local_caches command & ProfileSettingsView UI wiring", () => {
  it("invokes Rust clear_local_caches and displays freed size notice after confirmation", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "clear_local_caches") {
        return { freedBytes: 2 * 1024 * 1024, clearedEntries: 14 };
      }
      return jsonResponse({});
    });

    const direct = await clearLocalCachesInRust();
    expect(direct).toEqual({ freedBytes: 2 * 1024 * 1024, clearedEntries: 14 });
    expect(invokeMock).toHaveBeenCalledWith("clear_local_caches");

    invokeMock.mockClear();
    const el = mountElement(
      React.createElement(ProfileSettingsView, {
        isAuthorized: true,
        isDark: true,
        currentUser: CURRENT_USER,
        savedAccounts: [],
        preferences: DEFAULT_PREFS,
        readFloors: {},
        drafts: {},
        knownTopics: [],
        onUpdatePreferences: vi.fn(),
        onToggleDark: vi.fn(),
        onRequestLogin: vi.fn(),
        onOpenAuthSheet: vi.fn(),
        onOpenQrLoginSheet: vi.fn(),
        onRequestGuestLogin: vi.fn(),
        onOpenInAppUrl: vi.fn(),
        onRequestLogout: vi.fn(),
        onOpenTopicById: vi.fn(),
        onResumeComposerDraft: vi.fn(),
        onInspectUser: vi.fn(),
        onHistoryCleared: vi.fn(),
        onDraftsChanged: vi.fn(),
        onProfileUpdated: vi.fn(),
      })
    );

    act(() => {
      el.querySelector<HTMLButtonElement>('[data-testid="settings-group-toggle-network"]')!.click();
    });
    const rowBtn = findButtonByText(el, "清理本地缓存");
    expect(rowBtn).toBeTruthy();
    act(() => {
      rowBtn!.click();
    });
    const clearDialog = document.querySelector<HTMLDialogElement>('dialog[aria-label="清理缓存？"]')!;
    expect(clearDialog.textContent).toContain("清理缓存？");

    const confirmBtn = Array.from(clearDialog.querySelectorAll("button")).find(
      (btn) => (btn.textContent || "").trim() === "清理"
    );
    expect(confirmBtn).toBeTruthy();
    await act(async () => {
      confirmBtn!.click();
      await Promise.resolve();
    });
    await flushPromises();

    expect(invokeMock).toHaveBeenCalledWith("clear_local_caches");
    expect(el.textContent).toContain("已清理 2.0 MB");
  });
});

describe("P0-1: PublicUserCardModal full tabbed profile, safety guards, follow rollback & retry", () => {
  function mockFullAliceEndpoints(options?: {
    followingList?: Array<{ username: string }>;
    failToggleFollow?: boolean;
    topicPageCount?: number;
  }) {
    const topicPageCount = options?.topicPageCount ?? 20;
    const topicPage0 = Array.from({ length: topicPageCount }, (_, idx) => ({
      id: 50000 + idx,
      topicId: 5000 + idx,
      postNumber: 1,
      title: `主题标题 #${idx + 1}`,
      excerpt: `主题摘要 ${idx + 1}`,
      actionType: 4,
      createdAt: "2026-11-25T10:00:00Z",
      categoryId: 4,
    }));
    const topicPage1 = [
      {
        id: 60010,
        topicId: 6001,
        postNumber: 1,
        title: "第二页加载的主题",
        excerpt: "分页摘要",
        actionType: 4,
        createdAt: "2026-11-20T10:00:00Z",
        categoryId: 4,
      },
    ];

    invokeMock.mockImplementation(async (cmd: string, args: any) => {
      if (cmd === "discourse_call") {
        const p = args?.params ?? {};
        if (args?.op === "fetch_public_user_profile" && p.username === "alice") {
          return {
            id: 42,
            username: "alice",
            displayName: "Alice Lin",
            avatarTemplate: "/user_avatar/linux.do/alice/{size}/1.png",
            trustLevel: 3,
            moderator: true,
            title: "核心维护者",
            bioExcerptHtml:
              '欢迎访问 <a href="https://example.org/blog">我的博客</a> 和 <a href="https://linux.do/t/topic/8888/3">精华帖</a>',
            primaryGroupName: "devs",
            createdAt: "2024-03-15T08:00:00Z",
            lastSeenAt: "2026-11-25T12:00:00Z",
            location: "上海",
            websiteUrl: "https://alice.dev",
            websiteName: "alice.dev",
            likesReceived: 1280,
            likesGiven: 340,
            daysVisited: 265,
            timeReadSeconds: 72000,
            topicsEntered: 980,
            postsReadCount: 15400,
            topicCount: 12,
            postCount: 45,
            solvedCount: 18,
            badgeCount: 2,
            canFollow: true,
            isFollowing: Boolean(
              (options?.followingList ?? []).some((u) => u.username.toLowerCase() === "alice")
            ),
            isFollowedHint: Boolean(
              (options?.followingList ?? []).some((u) => u.username.toLowerCase() === "alice")
            ),
            status: { emoji: "☕", description: "写代码中" },
            badges: [
              {
                id: 10,
                name: "精选徽章",
                description: "简介",
                badgeTypeId: 2,
                grantCount: 88,
              },
            ],
          };
        }
        if (args?.op === "fetch_user_actions") {
          if (String(p.filter || "") === "4" && Number(p.offset || 0) === 20) {
            return { items: topicPage1, rawActions: [] };
          }
          if (String(p.filter || "") === "4") {
            return { items: topicPage0, rawActions: [] };
          }
          return {
            items: [
              {
                id: 70015,
                topicId: 7001,
                postNumber: 5,
                title: "最新一条回复动态",
                excerpt: "动态正文摘录",
                actionType: 5,
                createdAt: "2026-11-26T01:00:00Z",
                categoryId: 4,
              },
            ],
            rawActions: [],
          };
        }
        if (args?.op === "fetch_user_badges") {
          return {
            badges: [
              {
                id: 10,
                name: "精选徽章",
                description: "优质回复获得",
                badgeTypeId: 2,
                grantCount: 88,
                count: 3,
                grantedAt: "2025-08-01",
                isEarned: true,
              },
              {
                id: 20,
                name: "常驻老友",
                description: "连续活跃",
                badgeTypeId: 1,
                grantCount: 15,
                count: 1,
                grantedAt: "2025-09-12",
                isEarned: true,
              },
            ],
            rawBadges: [],
            rawUserBadges: [],
          };
        }
        if (args?.op === "fetch_user_follow_list") {
          return {
            users: (options?.followingList ?? []).map((u) => ({
              username: u.username,
              displayName: u.username,
              avatarTemplate: "",
              isFollowing: true,
            })),
          };
        }
        if (args?.op === "toggle_follow_user") {
          if (options?.failToggleFollow) {
            throw JSON.stringify({
              code: "rate_limited",
              messageZh: "操作过于频繁，请稍后再试",
              status: 429,
              retryable: true,
              isChallenge: false,
              isUnauthenticated: false,
            });
          }
          return { ok: true, following: Boolean(p.follow) };
        }
      }
      return jsonResponse({});
    });
  }

  it("renders full 540px profile with status emoji+text, 6 metadata items, 3+5 stats, bio link guards, pagination & lazy badges", async () => {
    mockFullAliceEndpoints();
    const onOpenTopic = vi.fn();
    const onOpenSiteBadges = vi.fn();
    const onInspectBadge = vi.fn();
    const onClose = vi.fn();

    const el = mountElement(
      React.createElement(PublicUserCardModal, {
        username: "alice",
        isAuthorized: true,
        currentUsername: "lucas",
        onStartPm: vi.fn(),
        onOpenTopic,
        onInspectBadge,
        onOpenSiteBadges,
        onClose,
      })
    );
    await flushPromises();

    // 540px modal shell + identity header + moderator shield + inline status emoji & description
    expect(el.innerHTML).toContain("w-[540px]");
    expect(el.textContent).toContain("Alice Lin");
    expect(el.textContent).toContain("@alice · Lv.3 活跃用户");
    expect(el.querySelector('[aria-label="版主"]')).toBeTruthy();
    expect(el.textContent).toContain("☕");
    expect(el.textContent).toContain("写代码中");

    // Tap @username copies raw user ID without mutating inline handle text and shows portaled toast capsule
    const writeTextSpy = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: writeTextSpy },
    });
    const copyHandleBtn = el.querySelector('[data-testid="public-user-handle-copy"]') as HTMLButtonElement | null;
    expect(copyHandleBtn).toBeTruthy();
    await act(async () => {
      copyHandleBtn!.click();
      await Promise.resolve();
    });
    expect(writeTextSpy).toHaveBeenCalledWith("alice");
    expect(copyHandleBtn!.textContent).toBe("@alice");
    const toastEl = el.querySelector('[data-testid="lindo-floating-toast-pill"]');
    expect(toastEl).toBeTruthy();
    expect(toastEl?.textContent).toContain("已复制 @alice");

    // 6 metadata items
    expect(el.textContent).toContain("加入于 2024-03-15");
    expect(el.textContent).toContain("最近活跃");
    expect(el.textContent).toContain("主用户组 devs");
    expect(el.textContent).toContain("所在地 上海");
    expect(el.textContent).toContain("alice.dev");
    expect(el.textContent).toContain("已解答 18");

    // 3+5 community stats toggle
    expect(el.textContent).toContain("获赞");
    expect(el.textContent).toContain("访问天数");
    expect(el.textContent).toContain("阅读时长");
    expect(el.textContent).not.toContain("浏览话题");
    const expandStatsBtn = findButtonByText(el, "社区数据");
    expect(expandStatsBtn).toBeTruthy();
    act(() => {
      expandStatsBtn!.click();
    });
    expect(el.textContent).toContain("浏览话题");
    expect(el.textContent).toContain("阅读帖子");
    expect(el.textContent).toContain("送出赞");
    expect(el.textContent).toContain("发表主题");
    expect(el.textContent).toContain("发表回复");

    // Bio external link -> opens 5-tier ExternalLinkSafetyModal
    const blogAnchor = Array.from(el.querySelectorAll("a")).find((a) =>
      (a.textContent || "").includes("我的博客")
    );
    expect(blogAnchor).toBeTruthy();
    act(() => {
      blogAnchor!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    });
    expect(el.textContent).toContain("即将离开 LINUX DO");
    expect(el.textContent).toContain("example.org");
    const cancelExtBtn = findButtonByText(el, "取消");
    act(() => {
      cancelExtBtn!.click();
    });

    // Website metadata button -> opens ExternalLinkSafetyModal for alice.dev
    const siteBtn = findButtonByText(el, "alice.dev");
    act(() => {
      siteBtn!.click();
    });
    expect(el.textContent).toContain("alice.dev");
    expect(el.textContent).toContain("即将离开 LINUX DO");
    act(() => {
      findButtonByText(el, "取消")!.click();
    });

    // Bio internal forum topic link -> routes directly to onOpenTopic
    const internalAnchor = Array.from(el.querySelectorAll("a")).find((a) =>
      (a.textContent || "").includes("精华帖")
    );
    act(() => {
      internalAnchor!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    });
    expect(onOpenTopic).toHaveBeenCalledWith(8888, "社区话题", 3);

    // 4 sticky tabs + topic tab offset pagination
    const topicsTab = findButtonByText(el, "主题 (12)");
    expect(topicsTab).toBeTruthy();
    await act(async () => {
      topicsTab!.click();
      await Promise.resolve();
    });
    await flushPromises();
    expect(el.textContent).toContain("主题标题 #1");

    const loadMoreBtn = findButtonByText(el, "加载更多");
    expect(loadMoreBtn).toBeTruthy();
    await act(async () => {
      loadMoreBtn!.click();
      await Promise.resolve();
    });
    await flushPromises();
    expect(el.textContent).toContain("第二页加载的主题");

    // Badges tab lazily calls /user-badges/alice.json, shows ×3 + grant date + site badges CTA
    const badgesTab = findButtonByText(el, "徽章 (");
    expect(badgesTab).toBeTruthy();
    await act(async () => {
      badgesTab!.click();
      await Promise.resolve();
    });
    await flushPromises();
    expect(el.textContent).toContain("常驻老友");
    expect(el.textContent).toContain("×3");
    expect(el.textContent).toContain("2025-08-01");

    const siteWallBtn = findButtonByText(el, "查看全站徽章墙");
    expect(siteWallBtn).toBeTruthy();
    act(() => {
      siteWallBtn!.click();
    });
    expect(onOpenSiteBadges).toHaveBeenCalledTimes(1);
  });

  it("gates guest Follow/PM to onRequestGuestLogin, cross-checks following list, rolls back on follow error, and offers Retry on load failure", async () => {
    mockFullAliceEndpoints();
    const onRequestGuestLogin = vi.fn();
    const onStartPm = vi.fn();

    // 1) Guest gating
    const guestEl = mountElement(
      React.createElement(PublicUserCardModal, {
        username: "alice",
        isAuthorized: false,
        onStartPm,
        onOpenTopic: vi.fn(),
        onRequestGuestLogin,
        onClose: vi.fn(),
      })
    );
    await flushPromises();

    act(() => {
      findButtonByText(guestEl, "+ 关注")!.click();
      findButtonByText(guestEl, "发私信")!.click();
    });
    expect(onRequestGuestLogin).toHaveBeenCalledTimes(2);
    expect(onRequestGuestLogin).toHaveBeenLastCalledWith("登录后发送私信", expect.any(String), {kind:"pm",recipient:"alice"});
    expect(onStartPm).not.toHaveBeenCalled();
    unmountActive();

    // 2) Authorized follow authoritative state from fetch_public_user_profile + rollback on error (never hits deprecated fetch_user_follow_list)
    mockFullAliceEndpoints({ followingList: [{ username: "alice" }], failToggleFollow: true });
    const authEl = mountElement(
      React.createElement(PublicUserCardModal, {
        username: "alice",
        isAuthorized: true,
        currentUsername: "lucas",
        onStartPm: vi.fn(),
        onOpenTopic: vi.fn(),
        onClose: vi.fn(),
      })
    );
    await flushPromises();
    expect(findButtonByText(authEl, "已关注")).toBeTruthy();
    expect(
      invokeMock.mock.calls.some(
        ([cmd, args]) => cmd === "discourse_call" && args?.op === "fetch_user_follow_list"
      )
    ).toBe(false);

    await act(async () => {
      findButtonByText(authEl, "已关注")!.click();
      await Promise.resolve();
    });
    await flushPromises();

    expect(findButtonByText(authEl, "已关注")).toBeTruthy();
    expect(authEl.querySelector('[role="alert"]')?.textContent).toContain("操作过于频繁");
    unmountActive();

    // 3) Load failure -> error + Retry button recovers cleanly
    let shouldFail = true;
    invokeMock.mockImplementation(async (cmd: string, args: any) => {
      if (cmd !== "discourse_call") return {};
      if (args?.op === "fetch_public_user_profile" && args.params?.username === "broken") {
        if (shouldFail) {
          throw JSON.stringify({
            code: "transient",
            messageZh: "暂时无法访问",
            status: 500,
            retryable: true,
            isChallenge: false,
            isUnauthenticated: false,
            rawError: "暂时无法访问",
          });
        }
        return {
          id: 9,
          username: "broken",
          displayName: "Recovered User",
          trustLevel: 2,
          avatarTemplate: "",
          badges: [],
        };
      }
      if (args?.op === "fetch_user_actions") {
        return { items: [], rawActions: [] };
      }
      return {};
    });

    const errEl = mountElement(
      React.createElement(PublicUserCardModal, {
        username: "broken",
        isAuthorized: false,
        onStartPm: vi.fn(),
        onOpenTopic: vi.fn(),
        onClose: vi.fn(),
      })
    );
    await flushPromises();
    expect(errEl.textContent).toContain("重试");
    expect(errEl.textContent).not.toContain("Recovered User");

    shouldFail = false;
    await act(async () => {
      findButtonByText(errEl, "重试")!.click();
      await Promise.resolve();
    });
    await flushPromises();
    expect(errEl.textContent).toContain("Recovered User");
  });
});

describe("我的页面", () => {
  it("shows one level and title, keeps account management, and groups diagnostics, updates and about", () => {
    const onCheckUpdate = vi.fn();
    const el = mountElement(
      React.createElement(ProfileSettingsView, {
        isAuthorized: true,
        isDark: true,
        currentUser: { ...CURRENT_USER, userTitle: "活跃用户" },
        savedAccounts: [],
        preferences: DEFAULT_PREFS,
        readFloors: {},
        drafts: {},
        knownTopics: [],
        onUpdatePreferences: vi.fn(),
        onToggleDark: vi.fn(),
        onRequestLogin: vi.fn(),
        onOpenAuthSheet: vi.fn(),
        onOpenQrLoginSheet: vi.fn(),
        onRequestGuestLogin: vi.fn(),
        onOpenInAppUrl: vi.fn(),
        onRequestLogout: vi.fn(),
        onOpenTopicById: vi.fn(),
        onResumeComposerDraft: vi.fn(),
        onInspectUser: vi.fn(),
        onHistoryCleared: vi.fn(),
        onDraftsChanged: vi.fn(),
        onProfileUpdated: vi.fn(),
        onCheckUpdate,
      })
    );

    expect(el.textContent?.match(/活跃用户/g)).toHaveLength(1);
    expect(el.querySelector('[title="Lv.3 活跃用户"]')?.textContent).toBe("Lv.3");
    expect(findButtonByText(el, "账号与偏好")).toBeUndefined();
    expect(findButtonByText(el, "网络加速")).toBeUndefined();
    // LD-193: All 5 canonical top-level groups render as navigation entries pushing dedicated secondary views
    for (const key of ["appearance", "reading", "navigation", "account", "network"]) {
      const entry = el.querySelector<HTMLButtonElement>(`[data-testid="settings-group-toggle-${key}"]`);
      expect(entry).toBeTruthy();
    }
    const shortcuts = el.querySelector('[role="group"][aria-label="快捷入口"]');
    expect(Array.from(shortcuts!.querySelectorAll("button"), b => b.textContent))
      .toEqual(["我的帖子", "收藏", "历史", "草稿", "活动"]);

    // Navigate into 账号与社区 secondary page -> hides top-level group entries, shows 账号管理
    act(() => {
      el.querySelector<HTMLButtonElement>('[data-testid="settings-group-toggle-account"]')!.click();
    });
    expect(el.querySelector('[data-settings-subpage="account"]')).toBeTruthy();
    expect(el.querySelector('[data-testid="settings-group-toggle-network"]')).toBeNull();
    expect(findButtonByText(el, "账号管理")).toBeDefined();

    // Return to Profile root via back button, then navigate into 网络与系统 secondary page
    act(() => {
      el.querySelector<HTMLButtonElement>('[data-testid="settings-subpage-back"]')!.click();
    });
    act(() => {
      el.querySelector<HTMLButtonElement>('[data-testid="settings-group-toggle-network"]')!.click();
    });
    expect(el.querySelector('[data-settings-subpage="network"]')).toBeTruthy();
    const rows = ["问题与建议反馈", "导出诊断日志", "检查更新", "Beta 版本", "关于 Lindo"]
      .map(label => findButtonByText(el, label)!);
    const buttons = Array.from(el.querySelectorAll("button"));
    const start = buttons.indexOf(rows[0]);
    expect(buttons.slice(start, start + rows.length)).toEqual(rows);
    act(() => rows[2].click());
    expect(onCheckUpdate).toHaveBeenCalledOnce();
  });

  it("deduplicates user badges by id, validates typed chat DTOs at runtime, guards unsafe cursors, and isolates badge listeners", async () => {
    invokeMock.mockImplementation(async (cmd: string, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_user_badges") {
        return {
          badges: [
            { id: 42, name: "常客", slug: "regular", badgeTypeId: 2, grantedAt: "2026-01-01" },
            { id: 42, name: "常客", slug: "regular", badgeTypeId: 2, grantedAt: "2026-01-02" },
            { id: 99, name: "热心", slug: "helpful", badgeTypeId: 3, grantedAt: "2026-01-03" },
          ],
        };
      }
      if (cmd === "discourse_call" && args?.op === "fetch_chat_history") {
        return {
          messages: [
            { id: 0, author: "invalid_zero", text: "drop", date: "" },
            { id: "not-a-num", author: "invalid_str", text: "drop", date: "" },
            {
              id: 101,
              author: "peer",
              text: "hello",
              date: "2026-01-01T00:00:00Z",
              attachments: [
                { id: 0, name: "bad", url: "" },
                { id: 7, name: "ok.png", url: "https://linux.do/uploads/ok.png", isImage: true },
              ],
            },
          ],
        };
      }
      if (cmd === "set_unread_badge") return null;
      throw new Error(`Unexpected invoke: ${cmd} ${JSON.stringify(args)}`);
    });

    const badges = await fetchUserBadges("lucas");
    expect(badges.map((b) => b.id)).toEqual([42, 99]);
    const cachedSnapshot = readCachedUserBadges("@Lucas");
    expect(cachedSnapshot.map((b) => b.id)).toEqual([42, 99]);
    expect(cachedSnapshot.every((b) => b.longDescription === undefined)).toBe(true);

    const history = await fetchChatHistory("lucas", 8);
    expect(history).toHaveLength(1);
    expect(history[0].id).toBe(101);
    expect(history[0].attachments).toHaveLength(1);
    expect(history[0].attachments?.[0].id).toBe(7);

    const channels = channelRows({
      directMessageChannels: [
        { id: 5, title: "DM", cursor: Number.MAX_SAFE_INTEGER + 10, members: [] },
        { id: 6, title: "DM2", cursor: 12, members: [] },
      ],
      channelTracking: {},
    });
    expect(channels.find((c) => c.id === 5)?.cursor).toBeUndefined();
    expect(channels.find((c) => c.id === 6)?.cursor).toBe(12);

    let siblingNotified = 0;
    const unsubBad = subscribeForumBadges(() => {
      throw new Error("boom");
    });
    const unsubGood = subscribeForumBadges(() => {
      siblingNotified += 1;
    });
    try {
      expect(() => publishForumBadges("test-isolation", false)).not.toThrow();
      expect(siblingNotified).toBe(1);
    } finally {
      unsubBad();
      unsubGood();
    }
  });

  it("ProfileBadgesTwoRow keeps 0-badge fallback, scrolls all badges across 2 balanced rows via wheel/drag, and keeps open-all docked", async () => {
    const inspected: GrantedBadge[] = [];
    let openedAll = 0;

    // 1. 0 badges -> single [徽章 >] fallback pill and no right-edge fade
    let container = mountElement(
      React.createElement(ProfileBadgesTwoRow, {
        badges: [],
        onInspectBadge: (badge: GrantedBadge) => inspected.push(badge),
        onOpenAll: () => {
          openedAll += 1;
        },
      }),
    );
    const emptyAllBtn = container.querySelector(
      '[data-testid="profile-badges-all-btn"]',
    ) as HTMLButtonElement | null;
    expect(emptyAllBtn).not.toBeNull();
    expect(emptyAllBtn?.textContent).toContain("徽章");
    expect(
      container.querySelector('[data-testid="profile-badges-right-fade"]'),
    ).toBeNull();
    act(() => {
      emptyAllBtn?.click();
    });
    expect(openedAll).toBe(1);
    unmountActive();

    // 2. Pure 2-row layout checks (0 badges, 1-row static, 2-row static, full balanced 2-row overflow)
    const manyBadges: GrantedBadge[] = Array.from({ length: 12 }, (_, idx) => ({
      id: idx + 1,
      name: idx % 2 === 0 ? `社区荣誉徽章编号${idx + 1}` : `Badge ${idx + 1}`,
      description: "",
      icon: "award",
      imageUrl: "",
      badgeTypeId: (idx % 3) + 1,
      badgeGroupingId: 1,
      count: idx === 0 ? 3 : 1,
      grantedAt: "2026-01-01T00:00:00Z",
    }));
    const emptyLayout = splitTwoRowBadgesWithPeek([], 320, 0, 1);
    expect(emptyLayout).toMatchObject({ row0: [], row1: [], totalInRow0: true, overflows: false });

    const oneRowStatic = splitTwoRowBadgesWithPeek(manyBadges.slice(0, 1), 420, 1, 1);
    expect(oneRowStatic.overflows).toBe(false);
    expect(oneRowStatic.totalInRow0).toBe(true);
    expect(oneRowStatic.row0.map((b) => b.id)).toEqual([1]);

    const twoRowStatic = splitTwoRowBadgesWithPeek(manyBadges.slice(0, 3), 300, 3, 1);
    expect(twoRowStatic.overflows).toBe(false);
    expect(twoRowStatic.totalInRow0).toBe(false);
    expect(twoRowStatic.row0.length + twoRowStatic.row1.length).toBe(3);

    const overflowLayout = splitTwoRowBadgesWithPeek(manyBadges, 280, manyBadges.length, 1);
    expect(overflowLayout.overflows).toBe(true);
    expect(overflowLayout.totalInRow0).toBe(false);
    expect(overflowLayout.row0.length).toBeGreaterThanOrEqual(1);
    expect(overflowLayout.row1.length).toBeGreaterThanOrEqual(1);
    expect(overflowLayout.row0.length + overflowLayout.row1.length).toBe(manyBadges.length);

    const narrowPicked = pickTwoRowBadges(manyBadges, 240, manyBadges.length, 1.28);
    expect(narrowPicked.length).toBe(manyBadges.length);

    // 3. Static few badges DOM must NOT show right fade
    container = mountElement(
      React.createElement(ProfileBadgesTwoRow, {
        badges: manyBadges.slice(0, 1),
        onInspectBadge: (badge: GrantedBadge) => inspected.push(badge),
        onOpenAll: () => {
          openedAll += 1;
        },
      }),
    );
    expect(
      container.querySelector('[data-testid="profile-badges-right-fade"]'),
    ).toBeNull();
    unmountActive();

    // 4. Overflowing badges -> all 12 badges rendered across 2 rows, vertical mouse wheel & drag scroll horizontally
    container = mountElement(
      React.createElement(ProfileBadgesTwoRow, {
        badges: manyBadges,
        onInspectBadge: (badge: GrantedBadge) => inspected.push(badge),
        onOpenAll: () => {
          openedAll += 1;
        },
      }),
    );
    const totalBtn = container.querySelector(
      '[data-testid="profile-badges-all-btn"]',
    ) as HTMLButtonElement | null;
    expect(totalBtn).not.toBeNull();
    expect(totalBtn?.textContent).toContain("全部 12 枚");
    expect(totalBtn?.className).toContain("whitespace-nowrap");
    expect(
      container.querySelector('[data-testid="profile-badges-right-fade"]'),
    ).not.toBeNull();

    const scroller = container.querySelector(
      '[data-testid="profile-badges-two-row"] .overflow-x-auto',
    ) as HTMLDivElement | null;
    expect(scroller).not.toBeNull();
    if (scroller) {
      Object.defineProperty(scroller, "clientWidth", { configurable: true, value: 300 });
      Object.defineProperty(scroller, "scrollWidth", { configurable: true, value: 720 });
      scroller.scrollLeft = 0;

      // Vertical mouse wheel (deltaY > 0) translates directly into horizontal scrollLeft
      act(() => {
        const wheelDown = new WheelEvent("wheel", { deltaY: 90, deltaX: 0, bubbles: true, cancelable: true });
        scroller.dispatchEvent(wheelDown);
        expect(wheelDown.defaultPrevented).toBe(true);
      });
      expect(scroller.scrollLeft).toBe(90);
      expect(container.querySelector('[data-testid="profile-badges-left-fade"]')).not.toBeNull();
      expect(container.querySelector('[data-testid="profile-badges-right-fade"]')).not.toBeNull();

      // Mouse grab-and-drag pans scrollLeft and suppresses accidental click on release
      act(() => {
        scroller.dispatchEvent(new MouseEvent("mousedown", { button: 0, clientX: 200, bubbles: true }));
        window.dispatchEvent(new MouseEvent("mousemove", { clientX: 120, bubbles: true }));
      });
      expect(scroller.scrollLeft).toBe(170);

      scroller.scrollLeft = 420;
      act(() => {
        window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
        scroller.dispatchEvent(new Event("scroll"));
      });
      expect(container.querySelector('[data-testid="profile-badges-left-fade"]')).not.toBeNull();
      expect(container.querySelector('[data-testid="profile-badges-right-fade"]')).toBeNull();

      // At right boundary (scrollLeft === maxScroll), wheel down releases to parent vertical page scroll
      const boundaryWheel = new WheelEvent("wheel", { deltaY: 60, deltaX: 0, bubbles: true, cancelable: true });
      scroller.dispatchEvent(boundaryWheel);
      expect(boundaryWheel.defaultPrevented).toBe(false);
    }

    const badgeBtns = Array.from(container.querySelectorAll("button")).filter(
      (btn) => btn !== totalBtn,
    );
    expect(badgeBtns.length).toBe(manyBadges.length);

    // Drag-end suppresses an immediate accidental click in the same gesture, then allows normal clicks on next tick
    act(() => {
      badgeBtns[0].click();
    });
    expect(inspected).toEqual([]);

    await new Promise((resolve) => setTimeout(resolve, 0));

    act(() => {
      badgeBtns[0].click();
      totalBtn?.click();
    });
    expect(inspected.map((b) => b.id)).toEqual([1]);
    expect(openedAll).toBe(2);
  });

  it("ProfileBadgesTwoRow renders a zero-CLS 2-row skeleton with default-on shimmer while loading", async () => {
    let container = mountElement(
      React.createElement(ProfileBadgesTwoRow, {
        badges: [],
        loading: true,
        enableAnimations: false,
        onOpenAll: () => {},
      }),
    );
    const skeleton = container.querySelector('[data-testid="profile-badges-skeleton"]');
    expect(skeleton).not.toBeNull();
    expect(skeleton?.getAttribute("aria-busy")).toBe("true");
    // Two rows reserve exact height before badges arrive, and shimmer is ON by default even when enableAnimations is false
    const rows = skeleton?.querySelectorAll(".flex.flex-nowrap.items-center");
    expect(rows?.length).toBe(2);
    expect(container.querySelector(".lindo-shimmer")).not.toBeNull();
    unmountActive();

    container = mountElement(
      React.createElement(ProfileBadgesTwoRow, {
        badges: [],
        loading: true,
        enableAnimations: true,
        onOpenAll: () => {},
      }),
    );
    expect(container.querySelector('[data-testid="profile-badges-skeleton"]')).not.toBeNull();
    expect(container.querySelector(".lindo-shimmer")).not.toBeNull();

    // Non-persist third-party fetch (`persistToDisk = false`, used by PublicUserCardModal)
    // must NOT write random third-party users into localStorage!
    window.localStorage.removeItem("lindo_user_badges_v1:public_visitor");
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "discourse_call") {
        return {
          badges: [{ id: 77, name: "访客勋章", description: "desc", tier: "bronze", count: 1 }],
        };
      }
      return null;
    });
    const publicBadges = await fetchUserBadges("public_visitor", false, false);
    expect(publicBadges.map((b) => b.id)).toEqual([77]);
    expect(readCachedUserBadges("public_visitor")).toEqual([]);
  });

  it("aligns ProfileWorkbench 我的帖子 shimmer, manual refresh feedback, and rounded-full error pills 1:1 with 收藏, and keeps ExpandableSetting L2 row title font-normal", async () => {
    let resolveTopics!: (val: any) => void;
    let callNum = 0;
    invokeMock.mockImplementation(async (cmd: string, args: any) => {
      if (cmd === "discourse_call" && args?.op === "fetch_user_actions") {
        callNum += 1;
        if (callNum === 1) {
          return await new Promise((resolve) => {
            resolveTopics = resolve;
          });
        }
        if (callNum === 2) {
          throw JSON.stringify({
            code: "challenge",
            messageZh: "需要完成站点安全验证",
            status: 403,
            retryable: true,
            isChallenge: true,
            isUnauthenticated: false,
          });
        }
        return {
          items: [
            {
              topicId: 3374964,
              postNumber: 1,
              title: "我的第一篇发布话题",
              excerpt: "内容摘要",
              createdAt: "2026-12-28T01:00:00Z",
              actionType: 4,
            },
          ],
        };
      }
      return {};
    });

    const container = mountElement(
      React.createElement(
        "div",
        null,
        React.createElement(ProfileWorkbenchPane, {
          section: "topics",
          isAuthorized: true,
          currentUser: {
            userId: 42,
            username: "jedilus",
            displayName: "Jedilus",
            avatarTemplate: "",
            trustLevel: 3,
          },
          readFloors: {},
          drafts: {},
          knownTopics: [],
          selectedTopicId: null,
          onSelectSection: () => {},
          onBackToProfile: () => {},
          onOpenTopicById: () => {},
          onSelectStandaloneDraft: () => {},
          onResumeComposerDraft: () => {},
          onRequestGuestLogin: () => {},
          onHistoryCleared: () => {},
          onDraftsChanged: () => {},
          onTriggerVerify: vi.fn(),
        }),
        React.createElement(ExpandableSetting, {
          icon: React.createElement("span", null, "I"),
          title: "启动默认首页页签",
          value: "动态",
          expanded: false,
          onToggle: () => {},
          children: null,
        }),
        React.createElement(ToggleSettingRow, {
          icon: React.createElement("span", null, "T"),
          title: "启动后自动打开首帖",
          checked: false,
          onChange: () => {},
        }),
        React.createElement(NavigationOrderSettings, {
          onChange: () => {},
        })
      )
    );

    // 1. Initial load renders 6 shimmer rows & top-bar spinning refresh button even with html.lindo-reduce-motion
    document.documentElement.classList.add("lindo-reduce-motion");
    try {
      expect(container.querySelectorAll(".lindo-shimmer").length).toBe(12);
      const refreshBtn = container.querySelector<HTMLButtonElement>(
        '[data-testid="profile-workbench-refresh-btn"]'
      );
      expect(refreshBtn).not.toBeNull();
      expect(refreshBtn!.querySelector('[data-refresh-state="spinning"]')).not.toBeNull();

      // Resolve empty list -> shows mascot empty state
      await act(async () => {
        resolveTopics({ items: [] });
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(container.textContent).toContain("暂未发布过话题");

      // 2. Click top-bar refresh -> fails with challenge -> renders rounded-full px-4 py-1 verify + retry pills
      await act(async () => {
        refreshBtn!.click();
        await Promise.resolve();
        await Promise.resolve();
      });
      const retryBtn = Array.from(container.querySelectorAll("button")).find(
        (b) => b.textContent?.trim() === "重试"
      )!;
      const verifyBtn = Array.from(container.querySelectorAll("button")).find(
        (b) => b.textContent?.trim() === "去验证"
      )!;
      expect(retryBtn).toBeTruthy();
      expect(verifyBtn).toBeTruthy();
      expect(retryBtn.className).toContain("rounded-full");
      expect(retryBtn.className).toContain("px-4");
      expect(verifyBtn.className).toContain("rounded-full");
      expect(verifyBtn.className).toContain("px-4");

      // 3. Click 重试 -> recovers and renders topic
      await act(async () => {
        retryBtn.click();
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(container.textContent).toContain("我的第一篇发布话题");

      // 4. L2 Settings row typography & alignment parity: ExpandableSetting, ToggleSettingRow, and NavigationOrderSettings all use font-normal + gap-3.5
      for (const label of ["启动默认首页页签", "启动后自动打开首帖", "主导航栏排序"]) {
        const titleNode = Array.from(container.querySelectorAll("span")).find(
          (s) => s.children.length === 0 && s.textContent === label
        )!;
        expect(titleNode).toBeTruthy();
        const rowFlex = titleNode.parentElement!;
        expect(rowFlex.className).toContain("gap-3.5");
        expect(rowFlex.className).toContain("font-normal");
        expect(rowFlex.className).not.toContain("font-medium");
      }
    } finally {
      document.documentElement.classList.remove("lindo-reduce-motion");
    }
  });

  it("ExternalLinkSafetyModal exposes both system default browser and in-app login-sharing window actions", () => {
    const onConfirm = vi.fn();
    const onConfirmInApp = vi.fn();
    const onCancel = vi.fn();
    const assessment = {
      tier: "STANDARD" as const,
      normalizedUrl: "https://welfare.example.com/oauth",
      hostname: "welfare.example.com",
      canRememberHost: true,
    };

    // Default Desktop mode (preferInApp = false): primary CTA is 默认浏览器打开, secondary is 应用内打开（复用登录态）
    const el1 = mountElement(
      React.createElement(ExternalLinkSafetyModal, {
        assessment,
        preferInApp: false,
        onConfirm,
        onConfirmInApp,
        onCancel,
      })
    );
    const inAppBtn = findButtonByText(el1, "应用内打开（复用登录态）");
    const defaultBtn = findButtonByText(el1, "默认浏览器打开");
    expect(inAppBtn).toBeTruthy();
    expect(defaultBtn).toBeTruthy();
    act(() => {
      inAppBtn!.click();
    });
    expect(onConfirmInApp).toHaveBeenCalledWith(false);
    expect(onConfirm).not.toHaveBeenCalled();

    // Opt-in in-app mode (preferInApp = true): primary CTA is 应用内打开, secondary is 默认浏览器打开
    onConfirm.mockReset();
    onConfirmInApp.mockReset();
    const el2 = mountElement(
      React.createElement(ExternalLinkSafetyModal, {
        assessment,
        preferInApp: true,
        onConfirm,
        onConfirmInApp,
        onCancel,
      })
    );
    const primaryInAppBtn = findButtonByText(el2, "应用内打开");
    const secondaryDefaultBtn = findButtonByText(el2, "默认浏览器打开");
    expect(primaryInAppBtn).toBeTruthy();
    expect(secondaryDefaultBtn).toBeTruthy();
    act(() => {
      secondaryDefaultBtn!.click();
    });
    expect(onConfirm).toHaveBeenCalledWith(false);
    expect(onConfirmInApp).not.toHaveBeenCalled();
  });
});
