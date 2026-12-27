# Lindo 自动退出登录根因分析与修复方案（2026-12-27 诊断日志）

> **来源日志**：`lindo-diagnostics-20261227-234816.log.txt`（覆盖 `2026-12-26 23:31` ～ `2026-12-27 23:48`，共 1,246 条记录）  
> **实测端 / 版本**：Android `Lindo v1.2.0-preview.20261227.2015 · build 248`（Samsung `SM-S9380`，Android SDK 37，WebView `159.0.8154.107`，`arm64-v8a`）  
> **对照基线**：`release/v1.2.0` (`7b0f1c3a`)  
> **分析性质**：只读源码核验与排障归档（未修改业务源码）

---

## 1. 排障结论一览

| 维度 | 结论 |
| --- | --- |
| **定性** | **`REAL_BUG`**（Lindo Android 在 VPN 下休眠切网存在 22ms 网关闪断与 `ProxyController` 异步清空漏洞，触发双出口泄漏并放大诱发官方服务端吊销会话） |
| **直接踢下线方** | **`linux.do` 官方服务端**（非 Lindo 本地丢失 Cookie 或误判踢人） |
| **核心诱因归属** | **Lindo 路由裂缝为主要诱因**（`ech_force_direct` + 常驻 VPN `tun0` 下，休眠唤醒切网瞬间把同一会话流量同时漏向美国 VPN `LAX` 与国内 Wi-Fi 直连 `HKG`），叠加全天模式切换与多端/官方会话策略 |
| **一句话根因** | `ech_force_direct` + `vpn=true` 从 47 分钟 Doze 唤醒并发生 `cell -> wifi` 切换时，`bestPhys` 瞬态为空（`physHandle == 0L`）绕过了 `7b0f1c3a` 的 Doze 保活判断，同时 `resolveSystemHttpProxyEndpoint()` 因 VPN 携带局域网 `exclusionList` 一刀切拒绝 `SystemTlsBridge`，导致网关停机并调用异步 `clearProxyOverride()`，唤醒首波请求漏进 `tun0`（`LAX`），1 秒后又切回 `wlan0`（`HKG`），造成单会话双出口撕裂。 |

---

## 2. 前因后果：24 小时完整时间线还原

### 2.1 日志中两次「退出登录」的本质区别

日志完整覆盖 24 小时，其中共有两次清除会话记录，性质完全不同：

| 时间（UTC+8） | 类型 | 关键日志证据 | 本质 |
| --- | --- | --- | --- |
| `2026-12-27 18:06:58` | **手动退出重登** | 无 `[SessionExpired]`，直接记录 `[CookieSweep] Clearing browser session cookies (reason=logout)` → 3s 后打开登录页，并在 `18:07:15` 通过浏览器 OTP 重新登录（`t#5b71f4`） | 当时切到 `smart_auto` 后发回复连续 5 次命中 CF `403 challenge`，用户主动退登重登；`18:10:40` 切回 `ech_force_direct` 后回复立刻 `200 ok`。 |
| `2026-12-27 23:47:51` | **自动掉登录** | `[DiscourseAuthDeny] HTTP 403 errorType=not_logged_in`（`LAX` 与 `HKG` 各一次）→ `[SessionCheck] status=404 browserHasT=true sessionGuest=true page=guest` → `[SessionExpired] attribution=dual_egress_force_direct_under_vpn` | **真正的自动掉登录**。本地 `t#cc4ba1` 完好在位且远未到期，但 `linux.do` 官方服务端已将该令牌作废。 |

> **健康对照组**：`18:07:21` 重新登录后至 `22:55:21` 的近 **5 小时**内，同一登录会话完成了 16 次 `_t` 正常自动轮换（`t#5b71f4 → t#d3e9ea → … → t#14ad7b → t#cc4ba1`），并平稳经历了 `20:35:35` 的 `build 248` 覆盖升级与多次进程冷启恢复（`diskT == browserT == resolvedT`），说明基础 Cookie 持久化与 `_t` 轮换链路本身没有丢票据。

---

### 2.2 自动掉登录关键链（`22:55:21` → `23:47:51`）

| 时间（UTC+8） | 事件 | 关键字段与 PoP 观察 |
| --- | --- | --- |
| `22:55:21.965` | 令牌正常轮换落盘 | `t#14ad7b -> t#cc4ba1`（`expires=2027-02-25 14:55:21 GMT`），`route=chat status=200 cfRay=...-SIN`，走 5G 物理网卡 `rmnet_data0` 直连，`sentTCount=1 sentRt=true loggedInHeader=true` |
| `22:55:26 ~ 46` | 过盾成功 | `SiteWindow` 完成 `/challenge` 验证，拿到新 `cf_clearance` |
| `22:55:47.750` | 切后台落盘 | `[RuntimeCookie] stage=pause, t=t#14ad7b->t#cc4ba1, rt=rt#45530f->rt#45530f` |
| `22:59:49 ~ 23:00:07` | 短暂亮屏后再次休眠 | `ReadingSync` 触发后台静默 `/challenge`，随后 `23:00:07.899` 进入后台休眠 **2,856s（47.6 分钟）**；期间无任何 `_t`/`_rt` 变更 |
| **`23:47:44.744`** | **异常转折点 1：唤醒瞬间误停网关** | `[EchGateway] Stopped BoringSSL ECH gateway (mode=ech_force_direct, vpn=true)`，触发 `clearWebViewProxyOverride()` |
| **`23:47:44.755`** | 休眠 47 分钟唤醒（已切 Wi-Fi） | `[Lifecycle] App resumed after 2856s (net=wifi,vpn\|tun0\|198.18.0.2)`；紧接着 `[NetworkChanged]` 记录 `active=false port=0 yield=true` |
| **`23:47:44.766`** | **仅 22ms 后重启新网关** | `[EchGateway] Started BoringSSL ECH gateway on 127.0.0.1:39893 (mode=ech_force_direct, vpn=true, bypass=true, iface=wlan0)`，异步提交 `setProxyOverride(39893)` |
| `23:47:44.859` | 后台静默续期超时退出 | `ReadingSync` 结束（`reason=timeout stage2Purged=false`），未清理任何登录态 |
| **`23:47:48.763`** | **双出口漏向 VPN + 首次官方 403** | `GET /chat/api/me/channels` 经 **`cfRay=a709774058eba30a-LAX`**（美国 VPN 出口）收到非挑战业务 JSON 403：`errorType=not_logged_in, err="You need to be logged in to do that."` |
| **`23:47:49.816`** | **1 秒后切回 Wi-Fi 直连 + 第二次官方 403** | `GET /notifications.json` 经 **`cfRay=a70977495ac7f08f-HKG`**（国内 Wi-Fi 物理直连出口）同样收到非挑战业务 JSON 403：`errorType=not_logged_in` |
| `23:47:50.108` | Lindo 双端点权威核验 | `[SessionCheck] source=background status=404 browserHasT=true sessionGuest=true page=guest`（`t#cc4ba1` 确实在浏览器 Cookie 中，但 `/session/current.json` 和首页 HTML 均确认为游客） |
| `23:47:51.547` | 正式切回访客模式 | `[SessionExpired] attribution=dual_egress_force_direct_under_vpn` → `[Session] reason=rust_bridge_session_expired, t=t#cc4ba1` → `[CookieSweep] reason=logout` |

### 2.3 故障因果时序图

```mermaid
sequenceDiagram
    autonumber
    participant OS as Android Connectivity/Doze
    participant ECH as EchGatewayManager (Android)
    participant WV as Chromium WebView (ProxyController)
    participant VPN as VPN tun0 (LAX)
    participant WLAN as 物理 wlan0 直连 (HKG)
    participant LD as linux.do 服务端

    Note over OS,LD: 22:55:21 5G 物理直连 (SIN) 轮换 t#cc4ba1 + rt#45530f，23:00:07 锁屏休眠 47.6 分钟
    OS->>ECH: 23:47:44.744 Doze 唤醒，onLost(rmnet_data0) 早于 wlan0 就绪到达 (physHandle=0)
    ECH->>ECH: 绕过 physHandle!=0 保活守卫 -> decideRoute 返回 shouldRun=false, yield=true
    ECH->>ECH: VPN 代理含局域网 exclusionList -> wantTlsBridge=false -> 停旧网关 38297
    ECH->>WV: 异步调用 ProxyController.clearProxyOverride()
    OS->>ECH: 23:47:44.766 (+22ms) onResume 扫到 wlan0 (canBindPhys=true)
    ECH->>WV: 启动新网关 39893，异步调用 ProxyController.setProxyOverride(39893)
    Note over WV: ProxyController 异步生效空窗期
    WV->>VPN: 23:47:48 GET /chat/api/me/channels 携带 t#cc4ba1 漏入 VPN
    VPN->>LD: 出口突变至美国机房 (cfRay=...-LAX)
    LD-->>WV: HTTP 403 JSON error_type=not_logged_in
    Note over WV: ProxyController 重绑 39893 生效
    WV->>WLAN: 23:47:49 (+1.05s) GET /notifications.json 走国内宽带直连
    WLAN->>LD: 出口跳回香港直连 (cfRay=...-HKG)
    LD-->>WV: HTTP 403 JSON error_type=not_logged_in
    WV->>LD: 23:47:50 /session/current.json (404) + GET / (guest), browserHasT=true
    LD-->>WV: 双端点确认游客态 -> Lindo 23:47:51 切至访客模式
```

---

## 3. 源码级根因定位

### 3.1 根因 1（主因）：Doze 唤醒切网瞬态 `physHandle == 0L` 击穿保活守卫

- **位置**：[`composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L974-L1014)
- **源码事实**：
  - 提交 `7b0f1c3a` 已针对 Doze 唤醒 `ENONET(64)/ENETUNREACH(101)` 增加了 `+700ms` 宽限保活逻辑（第 987–1005 行）：
    ```kotlin
    val rawCanBindPhys = !runtimeBindYielded && vpnNow && physHandle != 0L && NativeEchBridge.loaded &&
        runCatching { NativeEchBridge.nativeCanBindNetwork(physHandle) }.getOrDefault(false)
    if (rawCanBindPhys) {
        ...
    } else if (!runtimeBindYielded && vpnNow && physHandle != 0L && NativeEchBridge.loaded) {
        // Doze wake / radio transition briefly returned ENONET(64)/ENETUNREACH(101)
        // while EchDirect was already live: keep EchDirect intact until the +700ms re-probe!
        ...
    }
    ```
  - **漏洞所在**：当休眠期间发生 `rmnet_data0 -> wlan0` 切换时，`physicalCallback.onLost(rmnet_data0)` 会先把旧蜂窝句柄从 `physicalNetworks` 移除（[L523-L528](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L523-L528)），而新 `wlan0` 尚未通过回调或 `seedInitialNetworkSnapshot()` 补齐，此时 `bestPhysicalLocked()` 为 `null`，即 **`physHandle == 0L`**。
  - 由于第 987 行硬性要求 `physHandle != 0L`，保活分支被直接跳过，紧接着调用 `decideEchGatewayRoute(..., canBindPhys = false)`（[`crates/lindo-core/src/net/ech_routing.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/net/ech_routing.rs#L197-L207)），直接判成 `shouldRun = false, yielded = true`，撕毁了已在位的 `EchDirect` 网关。

### 3.2 根因 2（放大器）：VPN 代理带局域网 `exclusionList` 导致一刀切停网关并清空 `ProxyController`

- **位置**：
  - [`composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L711-L747)（`resolveSystemHttpProxyEndpoint()`）
  - [`composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L1192-L1355)（`shouldRun == false` 停机与 `clearWebViewProxyOverride()`）
- **源码事实**：
  - 第 717 行：
    ```kotlin
    if (!proxy?.pacFileUrl?.toString().isNullOrBlank() || !proxy?.exclusionList.isNullOrEmpty() ||
        !System.getProperty("socksProxyHost").isNullOrBlank() || nonProxyHostsBypassesForumTargets()) {
        return null
    }
    ```
  - 主流 Android 代理/VPN 工具（Clash Meta / FlClash / Sing-box / v2rayNG 等）在向系统声明 HTTP 代理时，几乎都会附带局域网排除表（如 `localhost,127.*,10.*,192.168.*`），导致 `proxy.exclusionList` 非空。
  - 这使得 `hasSysProxy == true`（因为 `linux.do` 不在排除表内），但 `resolveSystemHttpProxyEndpoint()` 返回 `null`，进而 `sysProxySupportedForBridge == false`、`wantTlsBridge == false`。
  - 于是只要 `shouldRun` 哪怕闪断 **22ms**，就会走入第 1320–1350 行停掉 BoringSSL 网关并调用 `ProxyController.clearProxyOverride()`；22ms 后新网关又重新 `setProxyOverride(39893)`。由于 `ProxyController` 修改在 Chromium 网络进程中**异步落地**（[L1446-L1452](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L1446-L1452)），唤醒瞬间的请求就会直接绕过本地网关漏进 `tun0` VPN。

### 3.3 根因 3（为什么确认不是 Lindo 误判踢人）

- **位置**：
  - [`crates/lindo-core/src/bridge/session.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/bridge/session.rs#L1050-L1125)（`observe_guest_session_detailed`）
  - [`crates/lindo-core/src/bridge/session.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/bridge/session.rs#L1435-L1466)（`expire_confirmed_session`）
  - [`crates/lindo-core/src/domains/session_auth.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/domains/session_auth.rs#L84-L113)（`classify_session_expiry_attribution`）
- **源码事实**：
  - Rust Core 的会话失效门控严格遵守不变式：**先验证浏览器 CookieStore 中 `_t` 确实存在（`browserHasT=true`）**，再同时发起 `GET /session/current.json` 和 `GET /` 首页 HTML 双端点核验；只有两者均排除 Cloudflare 挑战且一致确认游客态时才执行登出。
  - 本次 `23:47:50` 实测 `status=404 browserHasT=true sessionGuest=true page=guest`，证明 `t#cc4ba1` 确实在官方服务端侧已失效。
  - 同时 [`session_auth.rs#L101-L112`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/domains/session_auth.rs#L101-L112) 在 `mode == ech_force_direct && proxy_or_vpn_active` 时直接将本次失效归类为 `dual_egress_force_direct_under_vpn`（建议切 `smart_auto`），与日志中 `LAX` / `HKG` 双出口证据完全吻合。

### 3.4 跨三端横向核查（Three-Platform Parity）

按照 `AGENTS.md` §6 三端一等公民对齐要求，同步核查了另两端代码：

| 平台 | 关键代码位置 | 是否存在同类瞬态丢物理网卡闪断风险 |
| --- | --- | --- |
| **Android** | [`EchGatewayManager.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L974-L1014) | **是（本次实测触发）**：仅保护 `physHandle != 0L && errno ∈ {64,101}`，未保护 `physHandle == 0L` 切网空窗，且被 `exclusionList` 阻断 `SystemTlsBridge`。 |
| **HarmonyOS NEXT** | [`EchGatewayBridge.ets`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/core/network/EchGatewayBridge.ets#L755-L776) | **是（潜在同类缺陷）**：`findBestPhysicalNonVpnNetId()` 瞬态返回 `0` 或 `canBindNetwork` 瞬态失败时无宽限保活，直接翻转 `decision.yielded = true` 停网关并卸载 `ProxyController`。 |
| **Desktop (macOS/Win/Linux)** | [`ech_desktop.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/ech_desktop.rs#L1139-L1149) | **存在较轻风险**：合盖唤醒或 Wi-Fi 漫游瞬间若 `env.phys_if_index == 0`，`decide_desktop_ech_route` 会立刻返回 `(false, true)` 让出直连。 |

---

## 4. 已排除的干扰假设与并行外部因素

### 4.1 明确排除的假设（避免修复走弯路）

1. **排除「Chromium CookieStore 瞬态空读导致误踢」**：`23:47:50` 明确记录 `browserHasT=true`，且 `23:47:51.548` 登出瞬间 `CookieSentinel` 持有的仍是 `t=t#cc4ba1`，并非空读。
2. **排除「二维码扫码登录共享同一 token 互相轮换踢号」**：24 小时内仅在 `12-26 23:31` 与 `12-27 18:07` 执行过两次独立浏览器 OTP 授权，全程零二维码导入/导出记录。
3. **排除「覆盖安装 `build 248` 丢登录」**：`20:35:35` 升级至 `build 248` 后正常恢复 `t#dcfc16` 并稳定运行 3 小时以上，完成 4 次 `_t` 轮换（`t#d16ac8 → t#e25dee → t#5487f3 → t#14ad7b → t#cc4ba1`）。
4. **排除「`ReadingSync` 后台静默 `/challenge` 清除 `_t`」**：[`route_recycle.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/bridge/route_recycle.rs#L1562-L1645) 仅在 Stage-2 操作 `cf_clearance` 且本次日志明确 `stage2Purged=false`，`restore_quiet_bridge_after_silent_reading_sync` 为原地 `history.replaceState`，未触碰任何认证 Cookie。

### 4.2 无法从单端日志完全排除的并行外部因素

因为 `23:47:48.763`（唤醒后第一条记录的 API 响应）即已返回 `403 not_logged_in`，以下两类纯官方/多端原因也会在相同时间点呈现一致的 `403 not_logged_in`，日常排查时需同步核对：
- **账号全天跨洲/双出口漂移累积风控**：在 `21:50 ~ 22:23` 期间手动在 `ech_force_direct ↔ smart_auto ↔ system_default` 之间来回切换，加上直连 Anycast 节点在 `SJC / FRA / LAX / AMS / SIN / HKG` 间跳变，导致携带 `_t` + 动态 `_rt` 的同一会话在国内运营商 IP 与海外代理机房 IP 之间多次交替出现。
- **多端并发登录上限 / 他端操作**：如果在 `22:55 ~ 23:47` 手机息屏的 47 分钟内，同一账号在其他端执行过「退出登录/清除设备」，或同时活跃的客户端/浏览器设备数触发 Discourse 令牌上限淘汰最旧/异常会话，也会导致唤醒首请求立即 403。

---

## 5. 给 `lindo-dev` 的修复方案与落地清单

严格遵循 `AGENTS.md` §6（**单轨 Light DDD**、**三端一等公民对齐**、**Tier-0 边界保护**、**BDD 契约测试**）：

### 5.1 P0：在 `crates/lindo-core` 统一「活跃 `EchDirect` 切网物理句柄瞬态空窗」保活策略

- **归属层**：`crates/lindo-core/src/net/ech_routing.rs`（新增单轨纯决策函数 + FFI 命令暴露给 Android / HarmonyOS / Desktop，**不在各端散落写 `if/else` 影子策略**）
- **核心规则**：
  - 当 `mode == ech_force_direct && vpn_now && ech_direct_already_active` 时：
    - 若新探测出现 **`phys_handle == 0`**（`cell <-> wifi` 切换空窗）或 **`can_bind_phys == false`** 且 `errno ∈ {0, 64 (ENONET), 101 (ENETUNREACH)}`：
      - 第 1～2 次连续命中（总宽限约 `1.4s`，每次 `+700ms` 重探）：返回 **`KeepActiveAndRetry`**——**保持当前本地网关端口与 `ProxyController` 代理覆盖完全不动**，严禁停网关或执行 `clearProxyOverride()` 把请求漏进 VPN `tun0`；
      - 宽限内物理网卡就绪后，直接原地调用 `nativeUpdateNetwork(newPhysHandle, true)` 热切底层网卡绑定；
      - 仅当宽限重探耗尽后仍无可用物理网卡，或明确命中永久锁死错误码 `EPERM(1)` / `EACCES(13)` 时，才返回 **`YieldToSystem`** 卸载直连网关。
- **Android 端薄适配改造**（[`EchGatewayManager.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L943-L1014)）：
  - 当 `mode == FORCE_DIRECT && vpnNow && physHandle == 0L && activeGatewayPort > 0` 时，先同步执行一次 `seedInitialNetworkSnapshot()` 立即补齐已上线的 `wlan0` / `rmnet_data0`；若仍为 `0L`，交由上述 Rust Core 单轨保活决策决定 `KeepActiveAndRetry`（调度 `+700ms` `reconcileAsyncIfChanged()` 并直接 `return`），彻底消灭 22ms 闪断。
- **HarmonyOS 端同步对齐**（[`EchGatewayBridge.ets`](file:///Users/lucas/Lushuo/lindo/harmony-app/entry/src/main/ets/core/network/EchGatewayBridge.ets#L755-L785)）：
  - 在 `prevRouteMode === 'ech_direct' && mode === 'ech_force_direct' && vpnNow` 遇到 `physNetId === 0` 或非永久 `canBindPhys === false` 时，调用同一 Rust Core 保活决策，延迟 `+700ms` 重探，不立刻卸载 `webview.ProxyController`。
- **Desktop 端同步对齐**（[`ech_desktop.rs`](file:///Users/lucas/Lushuo/lindo/crates/lindo-core/src/ech_desktop.rs#L1139-L1149)）：
  - 在 `ForceDirect && env.tun_active` 唤醒漫游瞬态 `phys_if_index == 0` 时接入同一宽限保活判断。

### 5.2 P1：修复 Android `resolveSystemHttpProxyEndpoint()` 对局域网 `exclusionList` 的误杀

- **位置**：[`composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L711-L747)
- **改动点**：
  - 移除第 717 行 `!proxy?.exclusionList.isNullOrEmpty()` 的一刀切拒绝对齐逻辑，改为复用与第 677 行 `isSystemHttpProxySet()` 一致的 `ForumProxy` 检查——仅当 `exclusionList` 实际排除了 `linux.do` / `ldstatic.com` 等论坛目标域名时才返回 `null`；对常规局域网绕过表（`localhost,127.*,10.*,192.168.*`）允许正常解析系统代理端点，并在 `connectivityManager.defaultProxy` 已提供数值型 `host:port` 但 JVM `System.getProperty("https.proxyHost")` 为空时兜底回退读取 `proxy.host` / `proxy.port`。
  - 效果：即便真正发生 VPN Lockdown 退让，也能优先走原地切换 `SystemTlsBridge` 而非粗暴停机。

### 5.3 P2：观测与证据防丢失加固

- **停机前先落盘网关证据**：在 [`EchGatewayManager.kt`](file:///Users/lucas/Lushuo/lindo/composeApp/src/androidMain/kotlin/do_/linux/lindo/ech/EchGatewayManager.kt#L1330-L1350) 真正调用 `NativeEchBridge.nativeStopGateway()` 之前先调用一次 `recordSessionEvidence()`，防止唤醒窗口里最后几条 `GatewayCookie`（包含响应头 `setT` / `setRt` / `loggedOutHeader` / `cfRay`）随网关停止而丢失。
- **代理切换完成屏障**：在唤醒后的首批后台请求（如 `GET /chat/api/me/channels`、`GET /notifications.json`）发出前，确保遵守 `EchGatewayManager.awaitPendingProxyOverride()`，避免在 `ProxyController` 异步切换未落定前抢跑发包导致双出口交叉。

### 5.4 必补验证（BDD 契约测试 + Fast-Verify 门禁）

- **Rust Core BDD 场景**（`crates/lindo-core/tests/routing_bdd.rs`）：
  1. `Given` `ech_force_direct` + `vpn=true` 下 `EchDirect` 已在位运行，`When` 唤醒切网瞬间连续 1～2 次探测到 `phys_handle=0`（或 `errno=64/101`），`Then` 单轨决策返回 `KeepActiveAndRetry`，不触发 `yielded=true` 与代理卸载。
  2. `Given` 同上前提，`When` 宽限期内 `wlan0` 句柄恢复且 `can_bind_phys=true`，`Then` 复位瞬态计数并保持 `shouldRun=true, bypassVpn=true` 原地热切。
  3. `Given` 同上前提，`When` 命中 `EPERM(1)` / `EACCES(13)` 或超过宽限次数仍 `phys_handle=0`，`Then` 干净退让 `YieldToSystem`。
- **Android 单元测试**（`composeApp/src/commonTest/...`）：
  - 验证 `ProxyInfo` 携带局域网 `exclusionList`（`localhost,127.0.0.1,192.168.0.0/16`）时不再误杀 `SystemTlsBridge` 解析，而排除 `linux.do` 时仍正确返回 `null`。
- **验证门禁命令**：
  - Rust Core：`cargo test --manifest-path crates/lindo-core/Cargo.toml --locked --lib --tests`
  - Android：`scripts/fast-verify.sh --compose-only`
  - HarmonyOS 回归：`node scripts/test-harmony-regressions.cjs`

---

## 6. 修复发版前的用户侧临时规避建议

1. **手机常驻开着 VPN（梯子）时，尽量不要在「内置强制直连」和「代理优先 / 跟随系统」之间频繁来回切换**：固定使用同一出口模式（常驻 VPN 推荐固定 `智能模式 / smart_auto`，若节点本身对 CF 友好则全程单出口，完全没有 `LAX ↔ HKG` 撕裂风险）。
2. **减少同账号同时在线的客户端/浏览器会话数**：如同时在多台电脑（Lindo、MCP 客户端、多浏览器）登录了同一个 `@jedilus` 账号，建议定期清理闲置设备的会话，避免触发 Discourse 活跃 token 上限淘汰。
