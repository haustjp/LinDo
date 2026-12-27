# Lindo Desktop 消息页「总是要刷新一下才有」根因分析与全端修复方案（2026-12-28）

> **来源证据**：
> - 截图 1（进入「消息 → 通知 → 全部」）：页面无错误提示、无骨架屏，直接渲染空态 `暂无该类别通知`
> - 截图 2（手动点击刷新按钮后）：立刻正常渲染完整 60 条历史通知列表（`isamu`、`tiantian666`、`3 个回复`、`获得徽章` 等）
> - 诊断日志：`lindo-desktop-diagnostics-20261228-000920.log`（导出时间 `2026-12-27T16:09:20.920Z` / `2026-12-28 00:09:20 UTC+8`，共 403 条日志 + 40 条近期 Breadcrumb）
> **实测端 / 版本**：macOS (`aarch64`) · `Lindo Desktop v1.2.0`  
> **对照源码基线**：`release/v1.2.0` (`7b0f1c3a`)  
> **分析性质**：只读源码核验、日志毫秒级还原与修复方案设计（未修改任何业务源码）

---

## 1. 排障结论一览

| 维度 | 结论 |
| --- | --- |
| **定性** | **`REAL_BUG`**（`v1.2.0` 新引入的 MessageBus 长轮询与 Desktop `fetchNotificationsPage` 的 `notifCacheEpoch` 竞态叠加，形成 **~85%–94% 必现**的「正常 HTTP 200 响应被静默丢弃并回落空数组 `[]`」缺陷） |
| **影响端 / 版本** | **主症状（通知页空态需手动刷新）**：`desktop-tauri`（macOS / Windows / Linux）`v1.2.0`（及含 commit `29e4be10` 的 beta 版）<br>**同源副作用（MessageBus 自回声循环）**：Android `composeApp`（每 8s 冗余回查）与 HarmonyOS `harmony-app`（无间隔节流，存在每 1.5–3s 乒乓拉取与触发 CF 429 风险） |
| **一句话根因** | 切到「消息」Tab 挂载 `<MessagesView>` 后发出的 `GET /notifications.json?limit=60&silent=true` 会在 **1 RTT（~290ms）内触发服务端向 MessageBus `/notification/{userId}` 推送一条回声事件**；正在挂起的 `poll_message_bus` 长连接早于 39 KB 通知列表响应返回，回调 `App.tsx:3255` 立刻调用 `invalidateNotificationShortCache()`（`notifCacheEpoch++` 且 `shortNotifCache = null`）；几毫秒后真正携带 60 条通知的 HTTP 200 响应抵达 `notifications/api.ts:287`，因 `requestEpoch !== notifCacheEpoch` 被当成陈旧响应整包丢弃，并**静默返回 `{ items: shortNotifCache?.items ?? [], nextPageUrl: null }`（即空数组 `[]`）**，导致 `MessagesView` 误认为「服务端返回 0 条通知」而锁死在 `暂无该类别通知`，且因未读数 `0 <= 0` 永不自愈，直到用户手动点刷新撞进 MessageBus 1.5s 休眠空窗才恢复。 |

---

## 2. 铁证链：诊断日志毫秒级还原与数学闭合

### 2.1 `Traffic(60s)` 统计闭合（零网络失败，100% HTTP 200）

导出时间 `16:09:20.920Z`，过去 60 秒窗口（`16:08:20.920Z` ～ `16:09:20.920Z`）的流量统计：

```text
Traffic(60s) : total=19 (2xx=19, 429=0, chl=0, 5xx=0, err=0, bg=9, avg=2612ms, max=23260ms)
top=[
  CALL /discourse/fetch_current_session x6,
  CALL /discourse/poll_message_bus      x5,
  CALL /discourse/fetch_notifications_page x4,
  CALL /discourse/fetch_chat_channels   x3,
  CALL /discourse/mark_notifications_read x1
]
```

**关键数学闭合（`6 + 5 + 4 + 3 + 1 = 19`，`2xx = 19`，`err = 0`）**：
1. 过去 60 秒内发起了 **4 次 `fetch_notifications_page`**，**全部返回 HTTP 200**，没有任何网络超时、403、429、CF 挑战或 JSON 解析报错。
2. 然而在同一 60 秒的 `Recent Breadcrumbs` 中，`[Unread] source=list` **只出现了 1 次**（`16:09:01.916Z`，即用户手动刷新那一次）！
3. 遍历 [`desktop-tauri/src/lib/notifications/api.ts`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/notifications/api.ts#L245-L369) 的全部返回路径可知：在 `fetch_notifications_page` 实际发出网络请求且返回 HTTP 200 的前提下（前台调用 `backgroundCheck === undefined`、`isFirstPage === true`、且未切账号 `requestOwner === forum`），**唯一能够跳过 `publishForumBadges("list")` 的分支只有第 287–290 行的 `requestEpoch !== notifCacheEpoch`**！
4. 因此可 **100% 数学证明**：这 4 次均返回 HTTP 200 的通知列表请求中，有 **3 次（`16:08:25`、`16:08:50`、`16:08:59`）全部命中 `requestEpoch !== notifCacheEpoch` 并静默返回了空数组 `[]`**。

---

### 2.2 连续 6 个周期的精确时间线（精确到毫秒）

将日志末尾 40 条 Breadcrumb 与 `DiscourseMessageBusClient` 的最小间隔 `MIN_LONG_POLL_GAP_MS = 1,500ms` 对齐后，每个时间戳严丝合缝：

| 周期 | 时间（UTC，原日志） | 事件与耗时 | 数学推演与实际结果 |
| --- | --- | --- | --- |
| **#1** | `16:08:07.040Z` | `[UI] tab=MESSAGES` | `<MessagesView>` 挂载，发起 `GET /notifications.json?limit=60&silent=true` |
| | `16:08:07.325Z` | **`[Write] poll_message_bus -> 200 (16257ms)`** | **正好在切 Tab 后 `+285ms`（1 RTT）**，已挂起 16.26s 的长轮询被唤醒！触发 `invalidateNotificationShortCache()` + `syncUnreadNotificationsSilently({ force: true })` |
| | `16:08:09.381Z` | `[Unread] source=session notifications=0 pm=0` | 上述 `force: true` 触发的 `/session/current.json` 返回（距上次 `16:08:01.754Z` 仅 7.6s，小于 10s 焦点去重窗口，**证明 `/notification/{uid}` 回调确实执行**） |
| | `16:08:12.460Z` | `[Unread] source=list notifications=0 pm=0` | 首次列表落空后用户手动刷新，拿到通知 |
| **#2（对照：成功）** | `16:08:17.183Z` | `[Write] poll_message_bus -> 200 (356ms)` | 切 Tab **前 290ms** 长轮询刚结束，进入 **1.5s 休眠空窗**（至 `16:08:18.686Z`） |
| | `16:08:17.473Z` | `[UI] tab=MESSAGES` | 此时**没有在途长轮询**，发起 `GET /notifications.json` |
| | `16:08:17.783Z` | **`[Unread] source=list notifications=0`** | **仅用 310ms 成功渲染！** 因中途无人递增 `notifCacheEpoch` |
| | `16:08:18.993Z` | `[Write] poll_message_bus -> 200 (307ms)` | 1.5s 休眠结束（`16:08:18.686Z`）发起下次轮询，**1 RTT（307ms）立刻取回 `16:08:17.473Z` 遗留在服务端的 `/notification/{uid}` 事件** → `16:08:21.394Z` 触发 `source=session` 且**把刚写好的 `shortNotifCache` 清成 `null`！** |
| **#3（空屏）** | `16:08:25.532Z` | `[UI] tab=MESSAGES` | 距 #2 仅 8 秒，但 `shortNotifCache` 已被 `16:08:18.993Z` 销毁 → 重新冷请求 `GET /notifications.json`（此时长轮询已于 `16:08:18.993 + 1.5s = 16:08:20.493` 开启） |
| | `16:08:25.834Z` | **`[Write] poll_message_bus -> 200 (5341ms)`** | `16:08:20.493 + 5341ms = 16:08:25.834`！**切 Tab 后 `+302ms`** 长轮询抢先返回 → 调 `invalidateNotificationShortCache()` 递增 `notifCacheEpoch` 并置 `shortNotifCache = null` |
| | `16:08:27.945Z` | `[Unread] source=session notifications=0` | **缺失 `source=list`！** HTTP 200 的 60 条通知被丢弃返回 `[]`，用户面对空屏 6.5 秒后切去「我的」 |
| **#4（空屏）** | `16:08:50.297Z` | `[UI] tab=MESSAGES` | 此时长轮询已于 `16:08:25.834 + 1.5s = 16:08:27.335` 开启并静默挂起 23 秒 |
| | `16:08:50.595Z` | **`[Write] poll_message_bus -> 200 (23260ms)`** | `16:08:27.335 + 23260ms = 16:08:50.595`！**切 Tab 后 `+298ms`** 长轮询再次瞬间被唤醒 → 击杀在途 `fetchNotificationsPage` |
| | `16:08:51.138Z` | `[Unread] source=session notifications=0` | **再次缺失 `source=list`！** 再次空屏，用户 2 秒后切回「我的」 |
| **#5（空屏 / 截图 1）** | `16:08:59.147Z` | `[UI] tab=MESSAGES` | 此时长轮询已于 `16:08:50.595 + 1.5s = 16:08:52.097` 开启并挂起 7 秒 |
| | `16:08:59.435Z` | **`[Write] poll_message_bus -> 200 (7338ms)`** | `16:08:52.097 + 7338ms = 16:08:59.435`！**切 Tab 后 `+288ms`** 长轮询第 3 次瞬间被唤醒 → 再次击杀在途 `fetchNotificationsPage`，渲染 **`暂无该类别通知`（截图 1）** |
| **#6（刷新恢复 / 截图 2）** | `16:09:01.260Z` | `[Write] poll_message_bus -> 200 (325ms)` | `16:09:00.935` 开启的轮询被 `mark_notifications_read`（`16:09:01.262Z`, 282ms）唤醒，随即**进入 1.5s 休眠空窗**（至 `16:09:02.763Z`） |
| | `16:09:01.916Z` | **`[Unread] source=list notifications=0`** | 用户在休眠空窗内点击刷新，无在途长轮询干扰 → **`fetchNotificationsPage` 完整走完，60 条通知全部显示（截图 2）！** |
| | `16:09:03.124Z` | `[Write] poll_message_bus -> 200 (361ms)` | 1.5s 后下次轮询立刻在 361ms 取回 `16:09:01.916Z` 留下的 `/notification/{uid}` 回声 → `16:09:03.937Z` 再次 `source=session` 并再次清掉 `shortNotifCache`（为下一次切 Tab 埋好陷阱） |

### 2.3 故障因果时序图

```mermaid
sequenceDiagram
    autonumber
    participant UI as MessagesView (React)
    participant API as notifications/api.ts
    participant MB as MessageBus Long-Poll
    participant LD as linux.do (Discourse)

    Note over MB,LD: 长轮询已保持打开（挂起 5s~23s，占生命周期 ~90%）
    UI->>API: 用户切到「消息」Tab，MessagesView 重新挂载<br/>fetchNotificationsPage(null, false)<br/>记录 requestEpoch = N (shortNotifCache == null)
    API->>LD: GET /notifications.json?limit=60&silent=true (~39 KB JSON)
    LD-->>MB: 服务端收到请求后立即向 /notification/{uid} 推送状态事件 (~300 B)
    Note over MB: 小包 + 已建连长轮询，在 +285~302ms 抢先返回！
    MB->>API: App.tsx:3255 收到 /notification/{uid}<br/>无条件调用 invalidateNotificationShortCache()<br/>notifCacheEpoch: N -> N+1, shortNotifCache = null
    MB->>LD: 附带触发 syncUnreadNotificationsSilently({ force: true })<br/>额外请求 GET /session/current.json
    LD-->>API: HTTP 200 返回 60 条完整通知 (~39 KB 解析完成抵达 JS)
    API->>API: L287 校验 requestEpoch(N) !== notifCacheEpoch(N+1) 命中！<br/>跳过解析与 publishForumBadges("list")
    API-->>UI: 静默返回 { items: shortNotifCache?.items ?? [], nextPageUrl: null }<br/>即 { items: [], nextPageUrl: null }（无报错！）
    UI->>UI: setItems([]), hasLoadedNotifsOnce=true, setLoading(false)<br/>渲染「暂无该类别通知」（且 unreadCount=0 永不触发自愈）
    Note over MB: poll_message_bus 返回后进入 1.5s 休眠空窗
    UI->>API: 用户点击手动刷新按钮 (loadNotifications(true))
    API->>LD: GET /notifications.json?limit=60&silent=true
    LD-->>API: 休眠空窗内无长轮询抢跑，requestEpoch 保持一致
    API-->>UI: 正常返回 60 条通知，列表瞬间恢复！
    Note over MB: 1.5s 后长轮询恢复，立刻取回刷新产生的回声，再次清空 shortNotifCache
```

---

## 3. 源码级根因拆解（四层叠加）

### 3.1 根因 1（P0 主因）：`fetchNotificationsPage` 在 `requestEpoch !== notifCacheEpoch` 时直接丢弃 HTTP 200 数据并返回空数组 `[]`

- **源码位置**：[`desktop-tauri/src/lib/notifications/api.ts`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/notifications/api.ts#L78-L95)、[`desktop-tauri/src/lib/notifications/api.ts`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/notifications/api.ts#L271-L290)
- **问题代码**：
  ```ts
  export function invalidateNotificationShortCache(): void {
    notifCacheEpoch += 1;
    shortNotifCache = null;
    LindoDiscourseClient.clearInflightReadsForOp("fetch_notifications_page");
    ...
  }
  ...
  const requestEpoch = notifCacheEpoch;
  const requestOwner = forum;
  ...
  data = await LindoDiscourseClient.fetchNotificationsPage({ ... });
  if (requestOwner !== forum || requestEpoch !== notifCacheEpoch ||
      (backgroundCheck && (!backgroundCheck() || version !== forum.pageVersion))) {
    return { items: shortNotifCache?.items ?? [], nextPageUrl: shortNotifCache?.nextPageUrl ?? null };
  }
  ```
- **缺陷本质**：
  - 原设计意图（见 [`notificationUnreadSync.test.ts`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/__tests__/notificationUnreadSync.test.ts#L629-L682)）仅是为了防止**在途旧请求在更新的请求写完缓存后反向污染 `shortNotifCache`**。
  - 但实际写成了「只要 `notifCacheEpoch` 在途递增过，无论 `shortNotifCache` 是不是 `null`、无论调用方是不是前台 UI、甚至无论是不是翻页加载（`!isFirstPage`），一律直接丢弃刚收到的 HTTP 200 `data` 并返回 `shortNotifCache?.items ?? []`」。
  - 由于 `invalidateNotificationShortCache()` 刚刚把 `shortNotifCache` 置为 `null`，此处直接向前台 `MessagesView` 返回 **`{ items: [], nextPageUrl: null }`**。
  - **连锁破坏 1（首屏空态锁死）**：[`MessagesScreen.tsx`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/screens/MessagesScreen.tsx#L361-L379) 无法区分「服务端真的 0 条通知」和「结果被 epoch 吞掉」，直接执行 `setItems([])`、`setHasMoreNotifs(false)`、`setLoading(false)`，命中 [`MessagesScreen.tsx:1967-1971`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/screens/MessagesScreen.tsx#L1967-L1971) 展示 `暂无该类别通知`。且因当前 `unreadCount === 0`，[`MessagesScreen.tsx:683-692`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/screens/MessagesScreen.tsx#L683-L692) 的未读差额自愈（`if (unreadCount <= visibleUnreadCount) return;`）永不触发。
  - **连锁破坏 2（静默杀掉翻页）**：即使用户停留在消息页下拉翻页调用 `loadMoreNotifications()`（[`MessagesScreen.tsx:407-417`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/screens/MessagesScreen.tsx#L407-L417)），只要翻页期间任意事件触发 `invalidateNotificationShortCache()`，也会返回 `[]` 或第 0 页旧数据，导致 `newlyAdded.length === 0`，直接把 `setHasMoreNotifs(false)` 永久锁死。
  - **多路触发面（不仅限 MessageBus）**：以下任一回调在前台拉通知期间触发都会复现同一空屏 Bug：
    1. MessageBus `/notification/{userId}` 推送（[`App.tsx:3255`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/App.tsx#L3255)）—— **当前高频主因**
    2. 在阅读栏/聊天栏点击刷新触发全局 `markManualRetryIntent()` → `registerManualRetryListener(invalidateNotificationShortCache)`（[`notifications/api.ts:91`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/notifications/api.ts#L91)）
    3. 后台 `refreshCurrentUserSession` 返回未读数下降（[`topics/api.ts:103`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/topics/api.ts#L103)）或上升（[`App.tsx:2921`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/App.tsx#L2921)）
    4. 站点验证通过回调 `registerVerifySuccessListener`（[`notifications/api.ts:92-94`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/notifications/api.ts#L92-L94)）

---

### 3.2 根因 2（P0 触发器）：MessageBus `/notification/{userId}` 回调无视载荷内容，把每次 `GET /notifications.json` 的服务端自回声当成新消息

- **源码位置**：
  - Desktop：[`desktop-tauri/src/App.tsx`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/App.tsx#L3248-L3262)（commit `29e4be10` 新增）
  - Android：[`composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/LinDoApp.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/LinDoApp.kt#L2552-L2559)
  - HarmonyOS：[`harmony-app/entry/src/main/ets/core/network/HarmonyMessageBusClient.ets`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/core/network/HarmonyMessageBusClient.ets#L263-L273) & [`harmony-app/entry/src/main/ets/pages/Index.ets`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/pages/Index.ets#L662-L666)
- **问题代码（Desktop）**：
  ```ts
  const unsubNotif = discourseMessageBus.subscribe(
    `/notification/${currentUser.userId}`,
    () => {
      // Push totals can describe a read we have already applied locally.
      invalidateNotificationShortCache();
      void syncUnreadNotificationsSilently({ force: true, allowHidden: true });
    }
  );
  ```
- **为什么在 `v1.2.0` 从极罕见竞态变成了近乎必现**：
  1. 6/6 次日志实证表明：`linux.do` 对每次 `GET /notifications.json?limit=60&silent=true`（[`crates/lindo-core/src/discourse/notifications.rs:589`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/discourse/notifications.rs#L589)）都会在服务端向 `/notification/{user_id}` 推送一条 MessageBus 状态消息（即使所有通知已读、`unread=0` 且携带 `silent=true`）。
  2. 长轮询每次保持挂起 25–28 秒、仅休眠 1.5–3 秒，因此在任意时刻切入「消息」Tab，长轮询处于**已建连打开态**的概率约为 **85%–94%**。
  3. 仅 ~300B 的 MessageBus 推送通过已建连长连接在 `+285ms ~ +302ms` 抢先抵达，而 ~39 KB 的 `GET /notifications.json` 仍在传输/Rust 解析/IPC 返回路上 → **长轮询几乎每次必赢竞态** → `App.tsx:3255` 无条件 `invalidateNotificationShortCache()` → **精准击杀正在加载的前台请求**！
  4. **附带流量浪费**：回调完全忽略 Discourse 推送体中的 `unread_notifications` / `all_unread_notifications_count` / `last_notification`，导致即便是「未读仍为 0、无新通知 ID」的自回声，也会强制发起 `GET /session/current.json`（本次日志 60 秒内打了 **6 次 `fetch_current_session`**）。

---

### 3.3 根因 3（放大器）：切 Tab 卸载 `<MessagesView>` + 回声销毁 12s 短缓存，导致「每次回来都重踩坑」

- **源码位置**：[`desktop-tauri/src/App.tsx`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/App.tsx#L5220-L5222)（宽屏）与 [`desktop-tauri/src/App.tsx`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/App.tsx#L5687-L5689)（窄屏）
- **放大链条**：
  1. `currentTab === "MESSAGES" ? <MessagesView ... /> : ...` 条件渲染导致每次切到「首页 / 发现 / 我的」，`<MessagesView>` 都会被卸载，组件内 `items` 重置为 `[]`。
  2. 即便用户刚刚手动刷新成功（如周期 #2 `16:08:17.783Z`、周期 #6 `16:09:01.916Z`），1.5 秒后下一轮 `poll_message_bus` 会把刚才那次刷新产生的服务端回声拉回，并再次调用 `invalidateNotificationShortCache()` 把 `shortNotifCache` 销毁成 `null`！
  3. 结果：只要离开「消息」超过 1.5 秒再切回来，既没有组件态 `items`，也没有 `shortNotifCache`，**必然重新发起网络请求并再次撞上根因 1 + 根因 2**。这就是「每次进来都要再刷新一下才有」的完整解释。

---

### 3.4 三端横向审计（Android 与 HarmonyOS 隐患）

虽然「空屏 `暂无该类别通知`」仅发生在 Desktop（因为 Android 与 HarmonyOS 均没有 `notifCacheEpoch` 返回 `[]` 的逻辑），但 **根因 2（MessageBus `/notification/{userId}` 自回声）会跨三端触发不同表现的缺陷**：

| 平台 | 是否出现「空屏需手动刷新」 | 实际受 MessageBus 自回声影响 | 源码位置 |
| --- | --- | --- | --- |
| **Desktop (`desktop-tauri`)** | **是（高概率必现，P0）** | 击杀在途 `fetchNotificationsPage` 返回 `[]` + 每切一次 Tab 多打一次 `/session/current.json`（60s 内 6 次） | [`notifications/api.ts:287`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/notifications/api.ts#L287), [`App.tsx:3255`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/App.tsx#L3255) |
| **Android (`composeApp`)** | 否（`fetchUserNotificationsPage` 始终解析并返回） | **8 秒周期自激循环**：`GET /notifications.json` → 服务端推 `/notification/{uid}` → `LinDoApp.kt:2556` 调 `syncUnreadNotificationsNow()` → `probeRecentNotificationsQuietly()` **再次请求 `GET /notifications.json`** → 再次触发推送，仅靠 `8_000L` 去重兜底成每 8 秒一次死循环！ | [`LinDoApp.kt:2552-2557`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/LinDoApp.kt#L2552-L2557), [`LinDoApp.kt:1139`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/LinDoApp.kt#L1139) |
| **HarmonyOS (`harmony-app`)** | 否（`NotificationService.fetchPage` 无空回落） | **P1 高危乒乓请求风暴**：`Index.ets:663` `onNotificationEvent` 调 `refreshUnreadNotificationsQuietly()` → **再次请求 `GET /notifications.json`**，而 [`Index.ets:2564-2568`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/pages/Index.ets#L2564-L2568) **没有任何最小时间间隔节流**！前台打开消息后可能以 MessageBus 1.5–3s 节拍持续循环拉取 `/notifications.json`，极易诱发 Cloudflare 429！ | [`HarmonyMessageBusClient.ets:263-273`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/core/network/HarmonyMessageBusClient.ets#L263-L273), [`Index.ets:2558-2571`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/pages/Index.ets#L2558-L2571) |

---

### 3.5 已排除的干扰假设（避免开发走弯路）

1. **排除 Cloudflare 验盾 / 429 限流 / 网络丢包**：导出快照 `GuardState` 全 0、`CookieFlags: _t=true, _forum_session=true, cf_clearance=true (age=455s)`、`Traffic(60s)` 19/19 全部 `2xx`、`429=0, chl=0, 5xx=0, err=0`。
2. **排除登录态失效 / 游客态降级**：`Session: Authorized (user#0e6d17)`，`16:08:07`–`16:09:20` 无任何 401/403 或 `SessionCheck` 异常；历史日志中 `15:35:17` 的掉登录发生在本进程（`pid=36967`，`16:01:44` 启动）之前，与本次现象无关。
3. **排除隐藏桥接 WebView 空闲泊车（`BridgeIdleEvict`）**：本进程 `16:01:44` 启动后未发生泊车；且 `originReady=true`。
4. **排除前端筛选条件误选**：截图 1 明确选中 `全部`（`catFilter === "ALL"`），并非误选 `未读`。
5. **排除盲目修改 `/notifications.json` 请求参数加 `recent=true`**：Discourse `recent=true` 会切换为优先级排序并**移除 `load_more_notifications` 分页游标**，破坏通知中心历史分页；且即便服务端不回声，真实新通知在途到达同样会触发 `notifCacheEpoch` 竞态。因此不应靠改 URL 赌服务端行为，必须在客户端 + Rust Core 根治。

---

## 4. 完整解决方案（单轨 Light DDD + 三端对齐）

按照 `AGENTS.md §6` 架构原则：
- **跨端网络/MessageBus 策略**（`/notification/{uid}` 自回声识别与增量判定）统一沉淀到 **`crates/lindo-core`** 单轨实现，Desktop / Android / HarmonyOS 消费同一决策结果，绝不在三端各自写散落的 `if/else`。
- **Desktop 缓存与前台渲染修复**精准落在 `desktop-tauri/src/lib/notifications/api.ts` 与 `App.tsx`，零双轨、零破坏现有单测契约。

---

### 修复 1（P0 必做）：修复 Desktop `fetchNotificationsPage` 的 `notifCacheEpoch` 静默返空漏洞

- **归属文件**：[`desktop-tauri/src/lib/notifications/api.ts`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/notifications/api.ts#L271-L369)
- **设计原则**：
  1. **严格区分「会话切换/后台取消」与「同会话缓存失效」**：
     - `requestOwner !== forum`（退出登录或切换账号）：必须丢弃，返回 `{ items: [], nextPageUrl: null }`（严防串号）。
     - `backgroundCheck && (!backgroundCheck() || version !== forum.pageVersion)`（后台补查被更新的页面取代或已卸载）：跳过写缓存并早退。
  2. **同会话下若 `requestEpoch !== notifCacheEpoch`（在途期间发生缓存失效）**：
     - **情况 A（已有更新的请求回填了 `shortNotifCache`）**：即 `isFirstPage && shortNotifCache !== null`（保护 [`notificationUnreadSync.test.ts:629`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/__tests__/notificationUnreadSync.test.ts#L629) 的反污染契约）→ **不覆盖 `shortNotifCache` 与 `forum.list`**，直接返回更新的 `{ items: shortNotifCache.items, nextPageUrl: shortNotifCache.nextPageUrl }`。
     - **情况 B（`shortNotifCache === null`，尚无更新数据占位，或本次是翻页 `!isFirstPage`）**：
       - **绝不能返回 `[]`！**
       - 继续执行 `data` 完整解析与本地已读叠加（并且当 `readAllAtDispatch !== markAllNotificationsVersion` 时，无论是首页还是历史页都统一将本页标记 `read: true`）。
       - **跳过写入 `shortNotifCache` 与 `forum.list`**（保持「失效后不以旧响应污染缓存/未读角标」的原始不变式，让后续刷新仍走网络）。
       - 将解析后的完整 `page`（含全部 60 条通知与 `nextPageUrl`）直接返回给前台调用方 `MessagesView`！

- **最小改动示意（`desktop-tauri/src/lib/notifications/api.ts`）**：
  ```ts
  // 1. 仅在会话切换或后台检查已取消/过期时直接早退
  if (
    requestOwner !== forum ||
    (backgroundCheck && (!backgroundCheck() || version !== forum.pageVersion))
  ) {
    return { items: shortNotifCache?.items ?? [], nextPageUrl: shortNotifCache?.nextPageUrl ?? null };
  }

  const epochStale = requestEpoch !== notifCacheEpoch;
  // 2. 若在途期间失效，且已有更新请求写好了 shortNotifCache，则不污染缓存，直接返回更新的缓存页
  if (isFirstPage && epochStale && shortNotifCache) {
    return { items: shortNotifCache.items, nextPageUrl: shortNotifCache.nextPageUrl };
  }
  // 3. 若是后台请求且已过期（缓存被清空），直接静默放弃，不污染缓存
  if (backgroundCheck && epochStale) {
    return { items: [], nextPageUrl: null };
  }

  // ... 正常执行 avatarWarmups 与 parsed 映射 ...

  // 4. 若在途期间触发过「全部已读」，无论首屏还是翻页都不应闪回未读红点
  const overlayed =
    readAllAtDispatch !== markAllNotificationsVersion
      ? parsed.map((item) => ({ ...item, read: true }))
      : overlayNotificationsWithLocalState(parsed);

  const page = { items: overlayed, nextPageUrl: resolvedNextUrl };

  // 5. 若 epoch 已过期：向前台 UI 正常返回本次 HTTP 200 的真实数据，但不写入 shortNotifCache / 不回退 forum.list
  if (epochStale) {
    return page;
  }

  // ... 原有 shortNotifCache 更新、forum.list、publishForumBadges、drainPendingMarkReads 逻辑 ...
  ```

- **边界场景逐一验证**：
  - *既有单测 `notificationUnreadSync.test.ts:629`*：`stalePromise` 在 `freshPage` 写完 `shortNotifCache` 后才 resolve → 命中情况 A（`isFirstPage && epochStale && shortNotifCache`），不污染缓存 → **100% 兼容**。
  - *MessageBus 自回声击穿*：前台 `MessagesView` 在途被 `invalidateNotificationShortCache()` 置 `shortNotifCache = null` → 命中步骤 5，60 条真实通知直接上屏，彻底告别 `暂无该类别通知`。
  - *真实新通知在途到达*：步骤 5 先把 60 条通知上屏（不白屏、不写入脏缓存），紧接着 `App.tsx` 的 `unreadCount` 变更 / `requestNotifRefresh()` 触发 `MessagesView` 的 `silent = true` 静默刷新（`items.length > 0`），无闪烁把新通知插入顶部。
  - *在途翻页被失效打断*：`!isFirstPage && epochStale` 同样走步骤 5 正常返回下一页并保留 `nextPageUrl`，不再误把 `hasMoreNotifs` 置 `false`。

---

### 修复 2（P0 必做，单轨 Core + 三端）：在 Rust Core 统一过滤 MessageBus `/notification/{uid}` 自回声与无变化重复推送

- **归属层**：
  - **唯一策略源**：[`crates/lindo-core/src/net/message_bus_policy.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/net/message_bus_policy.rs) + [`crates/lindo-core/src/bridge/message_bus.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/bridge/message_bus.rs) + [`crates/lindo-core/src/bridge/site_transport.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/bridge/site_transport.rs)
  - **三端薄适配**：Desktop [`App.tsx`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/App.tsx#L3251-L3258) / [`messageBus.ts`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/messageBus.ts#L218-L243)、Android [`LinDoApp.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/LinDoApp.kt#L2552-L2557) / [`DiscourseMessageBusClient.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/core/network/DiscourseMessageBusClient.kt)、HarmonyOS [`HarmonyMessageBusClient.ets`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/core/network/HarmonyMessageBusClient.ets#L263-L273) / [`Index.ets`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/pages/Index.ets#L2558-L2571)
- **核心策略设计（纯函数状态机，放进 `MessageBusPolicyState`）**：
  1. **记录通知列表自发请求时间戳**：在 `BridgeEngine` 执行 `fetch_notifications_page`（首页）和 `mark_notifications_read` 时，调用 `rt.message_bus.note_local_notifications_activity(now_ms, in_flight: bool)` 记录最近一次本端主动拉取通知的时间与在途状态（账号切换时随 `on_session_changed()` 清空）。
  2. **对每条 `channel.starts_with("/notification/")` 的 MessageBus 消息提取语义摘要**：
     - 解析 Discourse 标准载荷字段：
       - `unread_notifications`
       - `unread_high_priority_notifications`
       - `all_unread_notifications_count`
       - `unread_private_messages` / `new_personal_messages_notifications_count`
       - `last_notification.notification.id`（或 `recent` 数组首项 ID 与已读位 `[id, read]`）
     - **分类规则 `classify_notification_push(data, now_ms) -> NotificationPushAction`**：
       - **`SuppressSelfEcho`（忽略，不刷列表/不打 session）**：
         - **规则 A（同态零未读重复回声）**：`all_unread == 0 && unread == 0 && unread_hp == 0 && unread_pm == 0`，且没有新增未知的 `last_notification_id` / 未读 `recent` 项，并且（距上次 `fetch_notifications_page` / `mark_notifications_read` 在 **6,000ms 关联窗口内** 或 与上次已观测的零未读指纹完全一致）。
         - **规则 B（纯重复状态帧）**：完整语义指纹（各未读计数 + `last_notification_id` + `recent` 摘要）与上一条已处理的 `/notification/{uid}` 事件**完全相同**，且距上次处理不足 **6,000ms**。
       - **`Actionable`（真正需要刷新未读与通知）**：
         - 任一未读计数发生变化（尤其是 `> 0`，或从 `> 0` 降为 `0` 表示他端已读）；
         - 出现更新的 `last_notification_id` 或 `recent` 首项变更（含「1→1 替换」新回复）；
         - 载荷结构异常/缺少预期数字字段时 **Fail-Open** 放行（但受 6s 内非变化防抖兜底，避免未知服务端改版导致漏通知，也避免死循环）。
  3. **跨端协议输出（零破坏兼容）**：
     - 在 `poll_message_bus_isolated` 返回的每条 `/notification/*` message 对象中，或直接对被判定为 `SuppressSelfEcho` 的消息附加字段 `"lindoSuppressedEcho": true`（保留 `message_id` 以便端侧依然正常推进 `cursors`，**严禁整条丢弃消息导致 cursor 卡住反复重拉**！）。
     - 三端薄适配收到 `msg.channel.startsWith("/notification/")` 时：
       - **先正常推进 cursor (`cursors.set(ch, mid)`)**；
       - 若 `msg.lindoSuppressedEcho === true`，跳过触发 `onNotificationEvent` / `invalidateNotificationShortCache()` / `syncUnreadNotificationsSilently()`！
  4. **HarmonyOS 额外安全兜底（与 Android 对齐）**：
     - 在 [`harmony-app/entry/src/main/ets/pages/Index.ets:2564`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/pages/Index.ets#L2564-L2568) 的 `refreshUnreadNotificationsQuietly()` 中补齐最小间隔守卫（如 `now - this.lastNotifPollMs < 8000`），与 Android [`LinDoApp.kt:1139`](file:///Users/lucas/Lushuo/lindo/composeApp/src/commonMain/kotlin/do_/linux/lindo/ui/LinDoApp.kt#L1139) 的 `8_000L` 节流对齐，双保险根绝乒乓请求风暴。

- **预期收益**：
  - Desktop：切入「消息」Tab 时不再因自回声销毁 `shortNotifCache`，不再每切一次就额外打 `GET /session/current.json`（60s 内无效请求从 6 次降至 0 次），且 12s 内重复切回「消息」秒开。
  - Android：彻底消除「打开消息 → 8 秒自激循环拉 `/notifications.json`」的隐蔽耗电与流量浪费。
  - HarmonyOS：彻底消除「1.5–3s 乒乓死循环拉 `/notifications.json`」的 Cloudflare 429 隐患。

---

### 修复 3（P1 体验加固）：Desktop 通知列表跨 Tab SWR 缓存与 `manualRetry` 作用域收口

1. **避免非通知页的手动刷新误杀在途通知请求**：
   - 当前 [`desktop-tauri/src/lib/notifications/api.ts:91`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/notifications/api.ts#L91) 将 `invalidateNotificationShortCache` 注册到了全局 `registerManualRetryListener`。
   - 这意味着用户在**右侧话题阅读器**或**聊天面板**点击刷新按钮调用 `markManualRetryIntent()` 时，也会全局递增 `notifCacheEpoch` 并清掉 `shortNotifCache`。
   - 建议：在 `markManualRetryIntent()` 保持只清 `shortNotifCache = null`（使下次拉取不命中旧缓存）或由 `MessagesView` 自己的刷新按钮局部触发，避免跨面板操作误递增 `notifCacheEpoch`；配合修复 1 后，即便递增也不会再返空。
2. **跨 Tab 切回零闪烁（可选 P2 优化）**：
   - `MessagesView` 切 Tab 卸载再挂载时，如果保留一份仅限当前账号会话内存的 last-known 快照（登出/切号立即清空）作为初始占位，再按 `SHORT_LIST_CACHE_TTL_MS`（12s）决定是否后台静默刷新，可同时消灭切 Tab 时的骨架屏闪烁（与 Android 的 `MessageLists` 跨 Tab 留存模型 1:1 对齐）。
3. **可观测性加固（可选 P2）**：
   - [`desktop-tauri/src/lib/session/desktopSessionContext.ts:212-220`](file:///Users/lucas/Lushuo/lindo/desktop-tauri/src/lib/session/desktopSessionContext.ts#L212-L220) 目前因 `!op.startsWith("fetch_") && !op.startsWith("search_")` 把 `poll_message_bus` 归类成了 `[Write]` Breadcrumb；可单独归类为 `[MessageBus]` 并在发生回声抑制时记录轻量 Breadcrumb，方便后续排障一眼识别。

---

## 5. 必补验证清单（BDD + 回归单测 + Fast-Verify）

> 遵循 `AGENTS.md §1 & §6`：所有测试按领域能力归档（严禁新建版本桶文件），禁止源码字符串断言与 `Ref*` 镜像。

### 5.1 Rust Core BDD 契约（`crates/lindo-core/tests/message_bus_bdd.rs`）

1. **`Given`** 账号已登录且刚发起/完成 `fetch_notifications_page`（当前未读为 0）  
   **`When`** 300ms 后 MessageBus 收到 `/notification/{uid}` 推送且载荷 `unread_notifications=0, all_unread_notifications_count=0` 且无新 `last_notification.id`  
   **`Then`** Core 标记该消息为 `lindoSuppressedEcho=true`（不触发端侧缓存失效与二次轮询），但**仍返回 `message_id`** 确保端侧正常推进 cursor。
2. **`Given`** 刚经历过一次零未读自回声抑制  
   **`When`** 随后收到 `/notification/{uid}` 推送携带 `unread_notifications=1`（或新的 `last_notification.id`，或从 `1 -> 0` 他端已读）  
   **`Then`** Core 立即判定为 `actionable`（不标记 suppressed），端侧立即刷新未读数与通知列表。
3. **`Given`** 收到结构未知/缺字段的 `/notification/{uid}` 推送（服务端改版场景）  
   **`When`** 超过防抖窗口  
   **`Then`** Core Fail-Open 放行，不会静音真实新消息；在 6s 防抖窗口内连续重复空包则受控抑制，杜绝死循环。
4. **`Given`** 切换账号 / 退出登录（`on_session_changed()`）  
   **`When`** 新账号收到首次 `/notification/{new_uid}` 推送  
   **`Then`** 旧账号指纹与自发请求时间戳已清空，绝不误抑制新账号事件。

### 5.2 Desktop 行为回归单测（`desktop-tauri/src/__tests__/notificationUnreadSync.test.ts`）

1. **核心复现用例（必补）**：  
   **`Given`** `shortNotifCache` 为 `null`，`MessagesView` 挂载并发起前台 `fetchNotificationsPage(null, false)`  
   **`When`** 请求在途时触发 `invalidateNotificationShortCache()`（模拟 MessageBus `/notification/{uid}` 抢先返回），随后网络返回 HTTP 200 及 60 条通知  
   **`Then`** `fetchNotificationsPage` **返回完整 60 条通知**（绝不返回 `[]`）、`MessagesView` 正常渲染通知列表（绝不显示 `暂无该类别通知`），同时 `shortNotifCache` 保持 `null`（不写入陈旧缓存）。
2. **翻页不中断用例（必补）**：  
   **`Given`** `MessagesView` 已加载第 0 页并触发 `loadMoreNotifications()` 拉取第 1 页  
   **`When`** 第 1 页在途时触发 `invalidateNotificationShortCache()`  
   **`Then`** 第 1 页数据仍正常追加到列表且 `hasMoreNotifs` 保持正确，不被误置为 `false`。
3. **既有反污染契约复验**：确认原有 `invalidateNotificationShortCache prevents stale in-flight /notifications.json from poisoning cache or coalescing new fetches` 用例继续 100% 通过。
4. **MessageBus 抑制端侧集成用例**：`DiscourseMessageBusClient` 收到带 `lindoSuppressedEcho: true` 的 `/notification/{uid}` 时，**cursor 正常更新至 `message_id`**，且订阅回调（`invalidateNotificationShortCache` / `syncUnreadNotificationsSilently`）不被调用。

### 5.3 Android & HarmonyOS 回归单测

- **Android**：在 `composeApp/src/commonTest/kotlin/do_/linux/lindo/MessageBusAndRichContentPolicyTest.kt` 补充 `lindoSuppressedEcho: true` 推进 cursor 但不触发 `/notification/{uid}` 回调的契约用例。
- **HarmonyOS**：在 `scripts/test-harmony-regressions.cjs` 补充 `HarmonyMessageBusClient` 收到 `lindoSuppressedEcho: true` 时推进 cursor、不触发 `onNotificationEvent`，且 `refreshUnreadNotificationsQuietly` 具备 `8,000ms` 最小间隔防抖的用例。

### 5.4 推荐验证门禁命令

```bash
# 1. Rust Core 单元测试 + MessageBus BDD 契约
cargo test --manifest-path crates/lindo-core/Cargo.toml --locked --lib --tests

# 2. Desktop TS 类型检查 + Vitest 通知同步单测 + 快速全量校验
scripts/fast-verify.sh --desktop-only

# 3. Android 受影响单测
./gradlew :composeApp:testDebugUnitTest --tests "do_.linux.lindo.MessageBusAndRichContentPolicyTest"

# 4. HarmonyOS Node 回归套件
node scripts/test-harmony-regressions.cjs
```
