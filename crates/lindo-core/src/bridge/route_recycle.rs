// @contract
// Owned state:    MAIN_WINDOW_ACTIVE, DOCK_BADGE_EPOCH, DOCK_BADGE_LOCK, NET_ENV_WAKE, BootstrapFlights
// Inputs/Events:  on_network_changed, handle_foreground_transition, ensure_ready*, bootstrap_once*
// Forbidden:      double-resetting unchanged route signature or evicting active modal
// Log tag:        [bridge.route_recycle]
// Targeted test:  cargo test --manifest-path crates/lindo-core/Cargo.toml --locked --test routing_bdd

use super::*;

/// Idle timeout (3 minutes) after which the hidden `lindo-bridge-host` WebView is parked to
/// `about:blank` (+ `SetMemoryUsageTargetLevel(LOW)` on Windows) to release `https://linux.do`
/// renderer Document/V8 RAM while keeping disk & browser cookie jars (`_t`, `_forum_session`,
/// `cf_clearance`) 100% intact.
pub(crate) const BRIDGE_IDLE_EVICT_MS: u64 = 180_000;

pub(crate) fn should_eagerly_warmup_bridge_at_startup(has_logged_in_user: bool) -> bool {
    has_logged_in_user
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn can_evict_idle_bridge(
    initialized: bool,
    already_evicted: bool,
    verifying: bool,
    login_window_open: bool,
    has_pending_connection: bool,
    active_fg_requests: usize,
    active_bridge_ops: usize,
    idle_elapsed_ms: u64,
) -> bool {
    initialized
        && !already_evicted
        && !verifying
        && !login_window_open
        && !has_pending_connection
        && active_fg_requests == 0
        && active_bridge_ops == 0
        && idle_elapsed_ms >= BRIDGE_IDLE_EVICT_MS
}

pub(crate) fn should_defer_passive_poll_for_lazy_or_evicted_bridge(
    passive_poll: bool,
    in_verification: bool,
    initialized: bool,
    is_logged_in: bool,
    bridge_evicted_idle: bool,
) -> bool {
    passive_poll && !in_verification && (bridge_evicted_idle || (!initialized && !is_logged_in))
}

/// Authenticated sessions must keep the hidden bridge origin alive so Discourse `MessageBus`
/// long-polling and background Message Center sync (`notifications.json`, `session/current.json`,
/// `chat/api/me/channels`) continue receiving messages & firing OS notifications without requiring
/// the user to manually open the Message Center tab.
/// - Desktop (`!host_managed_mobile`): keep alive whenever logged in (including hidden/minimized windows).
/// - Mobile (`host_managed_mobile`): keep alive while logged in and app is in foreground (`window_active`);
///   OS-backgrounded mobile sessions may still park after 3 minutes and wake on foreground resume.
pub(crate) fn should_keep_bridge_alive_for_message_sync(
    is_logged_in: bool,
    host_managed_mobile: bool,
    window_active: bool,
) -> bool {
    is_logged_in && (!host_managed_mobile || window_active)
}

pub(crate) fn is_authenticated_message_sync_url(method: &str, url: &str) -> bool {
    if !method.trim().eq_ignore_ascii_case("GET") {
        return false;
    }
    let clean = url.trim().split(['?', '#']).next().unwrap_or("");
    let Some(path) = clean
        .strip_prefix("https://linux.do/")
        .or_else(|| clean.strip_prefix("https://www.linux.do/"))
    else {
        return false;
    };
    matches!(
        path,
        "session/current.json"
            | "notifications.json"
            | "chat/api/me/channels"
            | "chat/api/me/channels.json"
    )
}

pub(crate) fn should_wake_evicted_bridge_for_message_sync(
    is_logged_in: bool,
    bridge_evicted_idle: bool,
    host_managed_mobile: bool,
    window_active: bool,
    method: &str,
    url: &str,
) -> bool {
    bridge_evicted_idle
        && should_keep_bridge_alive_for_message_sync(is_logged_in, host_managed_mobile, window_active)
        && is_authenticated_message_sync_url(method, url)
}

pub(super) static MAIN_WINDOW_ACTIVE: AtomicBool = AtomicBool::new(true);
pub(super) static DOCK_BADGE_EPOCH: AtomicU64 = AtomicU64::new(0);
pub(super) static DOCK_BADGE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub(super) static NET_ENV_WAKE: OnceLock<tokio::sync::Notify> = OnceLock::new();
pub(super) static SYSTEM_DNS_CHANGED: OnceLock<Notify> = OnceLock::new();

pub(super) fn net_env_wake() -> &'static tokio::sync::Notify {
    NET_ENV_WAKE.get_or_init(tokio::sync::Notify::new)
}

pub(crate) fn notify_system_dns_changed() {
    SYSTEM_DNS_CHANGED.get_or_init(Notify::new).notify_one();
}

pub fn set_main_window_active(active: bool) {
    let prev = MAIN_WINDOW_ACTIVE.swap(active, Ordering::AcqRel);
    if active && !prev {
        net_env_wake().notify_one();
        if let Some(eng) = global_core_host().and_then(|h| h.bridge_engine()) {
            let has_persisted_user = eng.state.lock().unwrap().current_user.is_some();
            let should_wake = {
                let rt = eng.inner.lock().unwrap();
                let is_logged_in = has_persisted_user || rt.host_user_api_key.is_some();
                is_logged_in && rt.bridge_evicted_idle && !rt.verifying && !rt.login_window_open
            };
            if should_wake {
                eng.last_active_bridge_use_ms
                    .store(now_epoch_ms(), Ordering::Release);
                spawn_async(async move {
                    let _ = eng.ensure_ready(false).await;
                });
            }
        }
    }
}

pub(crate) fn net_env_poll_interval(
    window_active: bool,
    has_native_path_monitor: bool,
) -> Duration {
    match (window_active, has_native_path_monitor) {
        (true, true) => Duration::from_secs(20),
        (true, false) => Duration::from_secs(15),
        (false, true) => Duration::from_secs(60),
        (false, false) => Duration::from_secs(45),
    }
}


pub(super) type BootstrapKey = (u64, u64);
pub(super) const BOOTSTRAP_FAILURE_COALESCE: Duration = Duration::from_secs(4);
pub(super) const BOOTSTRAP_BG_FAILURE_COALESCE: Duration = Duration::from_secs(45);
pub(super) const BOOTSTRAP_NON_INTERACTIVE_CHALLENGE_WAIT_MS: u64 = 3_000;
pub(super) const BOOTSTRAP_VISIBLE_WIDGET_CHALLENGE_WAIT_MS: u64 = 900;
/// P1-2: a non-interactive `/about` challenge often passes on its own shortly after the 3 s
/// first-paint budget expires. Requests re-probe the still-loaded hidden document at most this often.
pub(super) const BOOTSTRAP_CHALLENGE_RECHECK_MIN_INTERVAL: Duration = Duration::from_millis(2_000);
/// P1-3: minimum cooldown when the originally blocked read is still challenged after verification
/// (matches `Cf429AdaptiveClassifier::FIRST_BACKOFF`; repeats escalate to 60 s there).
pub(super) const CHALLENGED_PATH_MIN_COOLDOWN_MS: u64 = 30_000;
/// Bounded background re-checks after a non-interactive bootstrap challenge is declared,
/// measured from the moment the 3 s budget expired (+5 s, then +12 s).
pub(super) const BOOTSTRAP_CHALLENGE_BACKGROUND_RECHECKS_MS: [u64; 2] = [5_000, 12_000];

/// Whether a (re-)probe of the parked bridge document may clear a sticky bootstrap challenge.
/// Pure so the throttling rule is unit-testable.
pub(super) fn bootstrap_recheck_due(
    bootstrap_challenged: bool,
    verifying: bool,
    login_window_open: bool,
    last_recheck: Option<Instant>,
    now: Instant,
) -> bool {
    bootstrap_challenged
        && !verifying
        && !login_window_open
        && last_recheck.is_none_or(|at| now.saturating_duration_since(at) >= BOOTSTRAP_CHALLENGE_RECHECK_MIN_INTERVAL)
}

pub(super) struct BootstrapResult {
    pub(super) finished_at: Instant,
    pub(super) result: Result<(), String>,
}

pub(super) struct BootstrapFlight {
    pub(super) allow_synthetic: bool,
    pub(super) result: OnceCell<BootstrapResult>,
}

pub(super) type BootstrapTicket = (BootstrapKey, Arc<BootstrapFlight>);

#[derive(Default)]
pub(super) struct BootstrapFlights(StdMutex<Option<BootstrapTicket>>);

impl BootstrapFlights {
    #[cfg(test)]
    pub(super) fn join(&self, key: BootstrapKey, explicit_retry: bool, now: Instant) -> Arc<BootstrapFlight> {
        self.join_with_lane(key, explicit_retry, false, true, now)
    }

    pub(super) fn join_with_lane(
        &self,
        key: BootstrapKey,
        explicit_retry: bool,
        is_background: bool,
        allow_synthetic: bool,
        now: Instant,
    ) -> Arc<BootstrapFlight> {
        let coalesce = if is_background {
            BOOTSTRAP_BG_FAILURE_COALESCE
        } else {
            BOOTSTRAP_FAILURE_COALESCE
        };
        let mut slot = self.0.lock().unwrap();
        if let Some((active_key, active)) = slot.as_ref() {
            // A real-network bootstrap (`!allow_synthetic`) must NEVER coalesce onto a synthetic
            // `/__lindo_bridge__` flight (`active.allow_synthetic`).
            let synthetic_compatible = allow_synthetic || !active.allow_synthetic;
            if *active_key == key
                && synthetic_compatible
                && active.result.get().is_none_or(|round| {
                    !explicit_retry
                        && round.result.is_err()
                        && now.saturating_duration_since(round.finished_at) < coalesce
                })
            {
                return Arc::clone(active);
            }
        }
        let flight = Arc::new(BootstrapFlight {
            allow_synthetic,
            result: OnceCell::new(),
        });
        *slot = Some((key, Arc::clone(&flight)));
        flight
    }
}

// WebView2's Unknown is a real failure with value zero when IsSuccess is false.
// Reserve a distinct value for a new navigation or a received HTTP response.
#[cfg(any(windows, test))]
pub const NO_NAVIGATION_ERROR: i32 = -1;

#[cfg(any(windows, test))]
pub fn windows_navigation_notice(code: i32, stage: Option<&str>) -> String {
    if code == NO_NAVIGATION_ERROR { return String::new(); }
    if matches!(code, 0 | 9) {
        let reason = if code == 9 { "连接中断" } else { "连接未完成" };
        let action = if stage.is_some() { "请检查系统代理后重试" } else { "请检查网络后重试" };
        return format!("{reason}，{action}（WebView2 {code}）");
    }
    format!("WebView2 导航失败 ({code})")
}

pub(super) fn bootstrap_navigation_error(status: &Value) -> Option<&str> {
    status.get("error").and_then(Value::as_str).filter(|error| !error.trim().is_empty())
}

pub(super) struct SessionRecoveryResult {
    pub(super) key: [u8; 32],
    pub(super) finished: Instant,
    pub(super) recovered: bool,
}

pub const LOOP_HINT_ENV_DIRECT: &str = "direct";
pub const LOOP_HINT_ENV_SYSTEM_PROXY: &str = "system_proxy";
pub const LOOP_HINT_ENV_TUN: &str = "tun";
pub const LOOP_HINT_ENV_FAKE_IP: &str = "fake_ip";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChallengeLoopHintPayload {
    pub visible: bool,
    pub env: String,
    pub ech_mode: String,
}

impl ChallengeLoopHintPayload {
    pub fn new(visible: bool, env: &str, ech_mode: impl Into<String>) -> Self {
        Self {
            visible,
            env: env.to_string(),
            ech_mode: ech_mode.into(),
        }
    }
}


pub(super) const SILENT_READING_SYNC_QUIET_DWELL_MS: u64 = 5_000;

pub(crate) fn is_ech_direct_gateway_active() -> bool {
    let snap = crate::ech_desktop::current_snapshot();
    if crate::ech_desktop::is_host_managed() {
        return snap.active;
    }
    snap.active
        || (lindo_ech::current_gateway_port() > 0
            && matches!(
                lindo_ech::current_gateway_route_mode(),
                Some(lindo_ech::proxy::GatewayRouteMode::EchDirect)
            ))
}

pub(super) struct FgRequestGuard<'a>(&'a AtomicUsize, &'a AtomicU64, &'a AtomicBool);
impl<'a> FgRequestGuard<'a> {
    pub(super) fn enter(
        counter: &'a AtomicUsize,
        last_fg_ms: &'a AtomicU64,
        pending_silent_sync: &'a AtomicBool,
    ) -> Self {
        last_fg_ms.store(now_epoch_ms(), Ordering::Release);
        counter.fetch_add(1, Ordering::AcqRel);
        Self(counter, last_fg_ms, pending_silent_sync)
    }
}
impl Drop for FgRequestGuard<'_> {
    fn drop(&mut self) {
        self.1.store(now_epoch_ms(), Ordering::Release);
        let prev = self.0.fetch_sub(1, Ordering::AcqRel);
        if prev == 1 && self.2.load(Ordering::Acquire) {
            if let Some(app) = global_core_host().cloned() {
                if let Some(eng) = app.bridge_engine() {
                    eng.schedule_silent_reading_sync_wakeup(
                        &app,
                        SILENT_READING_SYNC_QUIET_DWELL_MS + 80,
                    );
                }
            }
        }
    }
}

pub(super) struct ActiveBridgeOpGuard<'a> {
    pub(super) counter: &'a AtomicUsize,
    pub(super) last_use_ms: &'a AtomicU64,
}
impl<'a> ActiveBridgeOpGuard<'a> {
    pub(super) fn enter(counter: &'a AtomicUsize, last_use_ms: &'a AtomicU64) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
        last_use_ms.store(now_epoch_ms(), Ordering::Release);
        Self {
            counter,
            last_use_ms,
        }
    }
}
impl Drop for ActiveBridgeOpGuard<'_> {
    fn drop(&mut self) {
        self.last_use_ms.store(now_epoch_ms(), Ordering::Release);
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(super) struct VerifyingFlagGuard<'a>(&'a StdMutex<BridgeRuntime>);
impl<'a> VerifyingFlagGuard<'a> {
    pub(super) fn enter(inner: &'a StdMutex<BridgeRuntime>, login: bool) -> Self {
        let active_mb_key = {
            let mut rt = inner.lock().unwrap();
            rt.verifying = true;
            rt.login_window_open = login;
            rt.origin_ready = false;
            rt.bootstrap_challenged = false;
            rt.bg_challenge_until = None;
            rt.active_message_bus_req_key.take()
        };
        if let Some(req_key) = active_mb_key {
            let cancel_js = format!(
                "(() => {{ try {{ if (window.__lindoCoreCancelHttp) window.__lindoCoreCancelHttp({}); }} catch (_) {{}} return true; }})()",
                json!(req_key)
            );
            spawn_async(async move {
                let _ = native_call("evaluate", json!({ "script": cancel_js }), 2).await;
            });
        }
        Self(inner)
    }
}
impl Drop for VerifyingFlagGuard<'_> {
    fn drop(&mut self) {
        let mut rt = self.0.lock().unwrap();
        rt.verifying = false;
        rt.verify_loop_active = false;
        rt.login_window_open = false;
    }
}


impl BridgeEngine {
    pub(super) fn enter_active_bridge_op(&self) -> ActiveBridgeOpGuard<'_> {
        {
            let mut rt = self.inner.lock().unwrap();
            rt.bridge_evicted_idle = false;
        }
        ActiveBridgeOpGuard::enter(&self.active_bridge_ops, &self.last_active_bridge_use_ms)
    }

    pub async fn try_evict_idle_bridge(&self) -> bool {
        // Mobile hosts (Android/HarmonyOS) park on a 100-byte synthetic `/__lindo_bridge__`
        // document; evicting it to `about:blank` saves ~0 bytes while wiping `window.__lindoCsrf`
        // and forcing avoidable wake reloads on next read.
        if crate::legacy::is_host_managed_encrypted_storage() {
            return false;
        }
        let Ok(_boot) = self.bootstrap_lock.try_lock() else {
            return false;
        };
        let Ok(_verify) = self.verify_lock.try_lock() else {
            return false;
        };
        let has_logged_in_user = self.state.lock().unwrap().current_user.is_some()
            || self.inner.lock().unwrap().host_user_api_key.is_some();
        if should_keep_bridge_alive_for_message_sync(
            has_logged_in_user,
            crate::ech_desktop::is_host_managed(),
            MAIN_WINDOW_ACTIVE.load(Ordering::Acquire),
        ) {
            return false;
        }
        let Ok(_acct) = self.account_lock.try_read() else {
            return false;
        };
        let Ok(_nav) = self.nav_lock.try_write() else {
            return false;
        };
        let has_pending_conn = self
            .verify_coord
            .lock()
            .unwrap()
            .pending_connection()
            .is_some();
        let active_fg = self.active_fg_requests.load(Ordering::Acquire);
        let active_ops = self.active_bridge_ops.load(Ordering::Acquire);
        let idle_ms = now_epoch_ms().saturating_sub(self.last_active_bridge_use_ms.load(Ordering::Acquire));
        {
            let rt = self.inner.lock().unwrap();
            if !can_evict_idle_bridge(
                rt.initialized,
                rt.bridge_evicted_idle,
                rt.verifying,
                rt.login_window_open,
                has_pending_conn,
                active_fg,
                active_ops,
                idle_ms,
            ) {
                return false;
            }
        }
        self.cancel_active_message_bus_poll();
        #[cfg(target_os = "windows")]
        {
            let parked = native_call("parkIdle", json!({}), 6)
                .await
                .ok()
                .and_then(|v| v.get("parked")?.as_bool())
                .unwrap_or(false);
            if !parked {
                return false;
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if native_call("navigate", json!({ "url": "about:blank" }), 6)
                .await
                .is_err()
            {
                return false;
            }
            Self::park_hidden_bridge_frame().await;
        }
        {
            let mut rt = self.inner.lock().unwrap();
            rt.origin_ready = false;
            rt.bridge_evicted_idle = true;
        }
        if let Some(app) = global_core_host() {
            emit_diag(
                app,
                "INFO",
                "SYSTEM",
                "BridgeIdleEvict",
                "隐藏桥接实例空闲满 3 分钟，已泊车至 about:blank 释放渲染进程内存",
                Some(&format!("idleSecs={}", idle_ms / 1000)),
            );
        }
        true
    }

    pub fn spawn_warmup(self: &Arc<Self>) {
        if self.warmup_spawned.swap(true, Ordering::SeqCst) {
            return;
        }
        let has_logged_in_user = self.state.lock().unwrap().current_user.is_some();
        if should_eagerly_warmup_bridge_at_startup(has_logged_in_user) {
            let eng = Arc::clone(self);
            spawn_async(async move {
                // Only warm same-origin `/about` when a persisted account exists; Welcome / cold guest
                // sessions stay 100% lazy (`0` forum WebView2 processes) until first real request or login.
                let _ = eng.ensure_ready(false).await;
            });
        }

        let eng_idle = Arc::clone(self);
        spawn_async(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                let _ = eng_idle.try_evict_idle_bridge().await;
            }
        });

        // Adaptive network / proxy / VPN watcher (backed off: 15–20s active, 45–60s hidden/unfocused;
        // macOS/iOS also receive instant `nw_path_monitor_t` interface/VPN callbacks).
        // Mobile HOST_MANAGED_ECH platforms (Android/HarmonyOS) push authoritative connectivity events
        // via `notify_network_changed` + `ug_sync_host_ech_snapshot` and MUST NOT run the desktop
        // `detect_net_env()` poller (whose signature format differs from `host|net=...`).
        if !crate::ech_desktop::is_host_managed() {
            let eng_net = Arc::clone(self);
            spawn_async(async move {
                let has_native_path_monitor = cfg!(any(target_os = "macos", target_os = "ios"));
                let initial_sig = tokio::task::spawn_blocking(|| {
                    crate::ech_desktop::detect_net_env().route_watch_signature()
                })
                .await
                .unwrap_or_default();
                eng_net.seed_observed_watch_signature(&initial_sig);
                let mut last_probe_at = Instant::now();
                let mut pending_dns_reconcile = false;
                loop {
                    let active = MAIN_WINDOW_ACTIVE.load(Ordering::Acquire);
                    let delay = if pending_dns_reconcile {
                        Duration::from_millis(250)
                    } else {
                        net_env_poll_interval(active, has_native_path_monitor)
                    };
                    tokio::select! {
                        _ = tokio::time::sleep(delay) => {}
                        _ = SYSTEM_DNS_CHANGED.get_or_init(Notify::new).notified() => {}
                        _ = net_env_wake().notified() => {
                            if last_probe_at.elapsed() < Duration::from_secs(5) {
                                continue;
                            }
                        }
                    }
                    if crate::ech_desktop::is_host_managed() {
                        break;
                    }
                    last_probe_at = Instant::now();
                    let new_sig = tokio::task::spawn_blocking(|| {
                        crate::ech_desktop::detect_net_env().route_watch_signature()
                    })
                    .await
                    .unwrap_or_default();
                    if eng_net.consume_watch_signature_change(&new_sig) {
                        if let Some(app) = global_core_host().cloned() {
                            eng_net.on_polled_watch_changed(&app).await;
                        } else {
                            let mode_pref = eng_net
                                .state
                                .lock()
                                .unwrap()
                                .preferences
                                .ech_routing_mode
                                .clone();
                            let mode = crate::ech_desktop::EchRoutingMode::from_pref(&mode_pref);
                            crate::ech_desktop::notify_network_route_changed();
                            let _ = tokio::task::spawn_blocking(move || {
                                crate::ech_desktop::reconcile_with_mode(mode)
                            })
                            .await;
                        }
                    } else {
                        let mode = crate::ech_desktop::EchRoutingMode::from_pref(
                            &eng_net.state.lock().unwrap().preferences.ech_routing_mode,
                        );
                        pending_dns_reconcile = crate::ech_desktop::needs_dns_route_reconcile(mode);
                        if pending_dns_reconcile
                            && eng_net.active_fg_requests.load(Ordering::Acquire) == 0
                            && !eng_net.inner.lock().unwrap().verifying
                        {
                            if let Ok(_nav) = eng_net.nav_lock.try_write() {
                                eng_net.bootstrap_route_generation.fetch_add(1, Ordering::AcqRel);
                                let snapshot = tokio::task::spawn_blocking(move || {
                                    crate::ech_desktop::reconcile_with_mode(mode)
                                })
                                .await
                                .unwrap_or_else(|_| crate::ech_desktop::current_snapshot());
                                let mut rt = eng_net.inner.lock().unwrap();
                                rt.origin_ready = false;
                                rt.bootstrap_challenged = false;
                                if let Some(app) = global_core_host() {
                                    crate::ech_desktop::notify_ui_ech_updated(app, &snapshot);
                                }
                                pending_dns_reconcile = false;
                            }
                        }
                    }
                }
            });
        }
    }

    pub(super) fn reset_network_route_state(&self, reset_cf_incumbent: bool) {
        let mb_recovered = {
            let mut rt = self.inner.lock().unwrap();
            rt.fetch_recovery = FetchRecovery::default();
            rt.bg_challenge_until = None;
            rt.post_verify_bg_quiet_until = None;
            rt.media_cooldown_until = None;
            rt.last_near_expiry_refresh_at = None;
            rt.pending_interactive_challenge = false;
            rt.screentrack.lock().unwrap().reset(true);
            rt.message_bus.on_network_changed()
        };
        self.pending_silent_reading_sync.store(false, Ordering::Release);
        self.silent_reading_sync_wakeup_seq.fetch_add(1, Ordering::AcqRel);
        self.cancel_active_message_bus_poll();
        if mb_recovered {
            if let Some(app) = global_core_host() {
                let _ = app.emit("lindo://message-bus-recovered", true);
            }
        }
        self.ech_micro_pacer.lock().unwrap().reset();
        self.verify_coord.lock().unwrap().reset_on_network_change();
        self.bg_challenge_tracker.lock().unwrap().reset();
        self.challenge_loop_detector
            .lock()
            .unwrap()
            .reset_on_network_change();
        {
            let mut auth = self.cf_authority.lock().unwrap();
            if reset_cf_incumbent {
                auth.reset();
            } else {
                auth.mark_rotation_open();
            }
        }
    }

    pub(super) fn emit_challenge_loop_hint_if_changed(&self, _app: &CoreHostHandle) {
        // Keep challenge_loop_detector telemetry for diagnostic reports without popping UI guidance.
        self.last_loop_hint_visible.store(false, Ordering::Release);
    }

    pub fn current_session_generation(&self) -> u64 {
        self.session_generation.load(Ordering::Acquire)
    }

    pub fn current_session_pin(&self) -> (u64, Option<String>, bool) {
        for _ in 0..3 {
            let gen_before = self.session_generation.load(Ordering::SeqCst);
            let (user, pending) = {
                let st = self.state.lock().unwrap();
                let user = st
                    .current_user
                    .as_ref()
                    .map(|u| u.username.trim().to_string())
                    .filter(|s| !s.is_empty());
                (user, st.account_change_pending)
            };
            let gen_after = self.session_generation.load(Ordering::SeqCst);
            if gen_before == gen_after {
                return (gen_before, user, pending);
            }
        }
        // Generation moved mid-snapshot: report transition active so writes abort cleanly.
        (self.session_generation.load(Ordering::SeqCst), None, true)
    }

    pub fn route_reset_count(&self) -> u64 {
        self.inner.lock().map(|rt| rt.route_reset_count).unwrap_or(0)
    }

    pub(super) fn seed_observed_watch_signature(&self, watch_sig: &str) {
        let mut rt = self.inner.lock().unwrap();
        if rt.last_observed_watch_signature.is_empty() {
            rt.last_observed_watch_signature = watch_sig.to_string();
        }
    }

    pub(super) fn consume_watch_signature_change(&self, watch_sig: &str) -> bool {
        let mut rt = self.inner.lock().unwrap();
        if rt.last_observed_watch_signature == watch_sig {
            return false;
        }
        rt.last_observed_watch_signature = watch_sig.to_string();
        true
    }

    pub fn compute_canonical_route_signature_and_watch() -> (String, String) {
        let snap = crate::ech_desktop::current_snapshot();
        if crate::ech_desktop::is_host_managed() {
            let phys_handle = lindo_ech::current_network_handle();
            // Do NOT include `snap.sticky_ip` here: `sticky_ip` naturally transitions from
            // `pending` to a live Anycast IP after the first request, and including it caused
            // every foreground resume on Android/Harmony to emit a false `NetworkChanged`,
            // flush H2 pools, clear CSRF, and thrash sticky IPs / CF colos continuously.
            let host_sig = format!(
                "host|net={phys_handle}|mode={}|proxy_vpn={}|tun={}|http_proxy={}",
                snap.mode,
                snap.proxy_or_vpn_active,
                snap.tun_active,
                snap.http_proxy
            );
            let canonical = crate::net_policy::build_api_webview_route_signature(
                snap.active,
                snap.listen_port,
                0,
                &host_sig,
            );
            return (canonical, host_sig);
        }
        let env = crate::ech_desktop::detect_net_env();
        let watch_sig = env.route_watch_signature();
        let env_sig = env.signature();
        let canonical = crate::net_policy::build_api_webview_route_signature(
            snap.active,
            snap.listen_port,
            0,
            &env_sig,
        );
        (canonical, watch_sig)
    }

    pub fn compute_canonical_route_signature() -> String {
        Self::compute_canonical_route_signature_and_watch().0
    }

    pub(super) async fn compute_canonical_route_signature_and_watch_async() -> (String, String) {
        tokio::task::spawn_blocking(Self::compute_canonical_route_signature_and_watch)
            .await
            .unwrap_or_else(|_| Self::compute_canonical_route_signature_and_watch())
    }

    pub fn evaluate_route_recycle_decision(
        &self,
        reason: &str,
        current_route_sig: &str,
        now_ms: u64,
    ) -> bool {
        let mut rt = self.inner.lock().unwrap();
        let healthy_or_recycling =
            (rt.origin_ready || rt.recycle_in_flight) && !rt.bootstrap_challenged && !rt.verifying;
        if crate::net_policy::should_skip_redundant_network_recycle(
            reason,
            healthy_or_recycling,
            current_route_sig,
            &rt.last_built_route_signature,
            rt.last_route_rebuild_at_ms,
            now_ms,
        ) {
            return false;
        }
        rt.last_built_route_signature = current_route_sig.to_string();
        rt.last_route_rebuild_at_ms = now_ms;
        rt.recycle_in_flight = true;
        rt.route_reset_count = rt.route_reset_count.saturating_add(1);
        true
    }

    pub fn evaluate_native_network_changed_decision(
        &self,
        native_path_sig: &str,
        watch_sig: &str,
        current_route_sig: &str,
        now_ms: u64,
    ) -> bool {
        let native_path_changed = {
            let mut rt = self.inner.lock().unwrap();
            rt.last_observed_watch_signature = watch_sig.to_string();
            let trimmed = native_path_sig.trim();
            if !trimmed.is_empty() {
                let explicit_host_event = trimmed.starts_with("host_net_event:");
                let changed = (explicit_host_event
                    || (rt.last_observed_native_path_signature != trimmed
                        && (!rt.last_observed_native_path_signature.is_empty()
                            || !rt.last_built_route_signature.is_empty()
                            || rt.initialized)))
                    && !rt.recycle_in_flight;
                rt.last_observed_native_path_signature = trimmed.to_string();
                changed
            } else {
                false
            }
        };
        if native_path_changed {
            let mut rt = self.inner.lock().unwrap();
            rt.last_built_route_signature = current_route_sig.to_string();
            rt.last_route_rebuild_at_ms = now_ms;
            rt.recycle_in_flight = true;
            rt.route_reset_count = rt.route_reset_count.saturating_add(1);
            return true;
        }
        self.evaluate_route_recycle_decision("network_changed_recycle", current_route_sig, now_ms)
    }

    pub fn evaluate_polled_watch_recycle_decision(
        &self,
        watch_sig: &str,
        current_route_sig: &str,
        now_ms: u64,
    ) -> bool {
        if !self.consume_watch_signature_change(watch_sig) {
            return false;
        }
        self.evaluate_route_recycle_decision("network_changed_recycle", current_route_sig, now_ms)
    }

    pub fn note_foreground_state_and_decide_recycle(
        &self,
        active: bool,
        current_route_sig: &str,
        now_ms: u64,
    ) -> Option<&'static str> {
        let mut rt = self.inner.lock().unwrap();
        if !active {
            if rt.foreground_paused_at_ms.is_none() {
                rt.foreground_paused_at_ms = Some(now_ms);
            }
            return None;
        }
        let paused_at = rt.foreground_paused_at_ms.take();
        if rt.last_built_route_signature.is_empty() {
            rt.last_built_route_signature = current_route_sig.to_string();
            return None;
        }
        let healthy_or_recycling =
            (rt.origin_ready || rt.recycle_in_flight) && !rt.bootstrap_challenged && !rt.verifying;
        if !current_route_sig.trim().is_empty() && current_route_sig != rt.last_built_route_signature {
            rt.last_built_route_signature = current_route_sig.to_string();
            rt.last_route_rebuild_at_ms = now_ms;
            rt.recycle_in_flight = true;
            rt.route_reset_count = rt.route_reset_count.saturating_add(1);
            return Some("network_changed_recycle");
        }
        let Some(paused_at_ms) = paused_at else {
            return None;
        };
        let paused_ms = now_ms.saturating_sub(paused_at_ms);
        if !crate::net_policy::should_arm_long_resume_recycle(
            paused_at_ms,
            paused_ms,
            rt.last_route_rebuild_at_ms,
            now_ms,
        ) {
            return None;
        }
        if crate::net_policy::should_skip_redundant_network_recycle(
            "long_resume_recycle",
            healthy_or_recycling,
            current_route_sig,
            &rt.last_built_route_signature,
            rt.last_route_rebuild_at_ms,
            now_ms,
        ) {
            return None;
        }
        rt.last_built_route_signature = current_route_sig.to_string();
        rt.last_route_rebuild_at_ms = now_ms;
        rt.recycle_in_flight = true;
        rt.route_reset_count = rt.route_reset_count.saturating_add(1);
        Some("long_resume_recycle")
    }

    pub(super) async fn execute_route_recycle(&self, app: &CoreHostHandle, reason: &str) {
        struct RecycleInFlightGuard<'a>(&'a StdMutex<BridgeRuntime>);
        impl Drop for RecycleInFlightGuard<'_> {
            fn drop(&mut self) {
                self.0.lock().unwrap().recycle_in_flight = false;
            }
        }
        let _in_flight_guard = RecycleInFlightGuard(&self.inner);
        self.bootstrap_route_generation.fetch_add(1, Ordering::AcqRel);
        let prev_snap = crate::ech_desktop::current_snapshot();
        let mode_pref = self
            .state
            .lock()
            .unwrap()
            .preferences
            .ech_routing_mode
            .clone();
        let mode = crate::ech_desktop::EchRoutingMode::from_pref(&mode_pref);
        crate::ech_desktop::notify_network_route_changed();
        let ech_snap = tokio::task::spawn_blocking(move || crate::ech_desktop::reconcile_with_mode(mode))
            .await
            .unwrap_or_else(|_| crate::ech_desktop::reconcile_with_mode(mode));
        crate::ech_desktop::notify_ui_ech_updated(app, &ech_snap);
        let (post_reconcile_sig, post_watch_sig) =
            Self::compute_canonical_route_signature_and_watch_async().await;
        {
            let mut rt = self.inner.lock().unwrap();
            rt.last_built_route_signature = post_reconcile_sig;
            rt.last_observed_watch_signature = post_watch_sig;
        }
        let route_flipped = prev_snap.active != ech_snap.active;
        if let Ok(_guard) = self.verify_lock.try_lock() {
            self.reset_network_route_state(route_flipped);
        }
        self.emit_challenge_loop_hint_if_changed(app);
        let summary = if reason == "long_resume_recycle" {
            "长时间后台恢复，已刷新连接状态并同步 ECH 路由策略"
        } else {
            "检测到网络或 VPN 路径切换，已同步 ECH 路由策略并清空陈旧冷却"
        };
        emit_diag(
            app,
            "INFO",
            "NET",
            "NetworkChanged",
            summary,
            Some(&ech_snap.diag_line),
        );
        // Clear JS CSRF cooldown & gently refresh `/about` only if idle and not verifying
        let should_refresh_live_bridge = self.active_fg_requests.load(Ordering::Relaxed) == 0
            && self
                .inner
                .lock()
                .map(|mut rt| rt.refresh_on_route_change(Instant::now()))
                .unwrap_or(false);
        if should_refresh_live_bridge {
            let _ = native_call(
                "evaluate",
                json!({ "script": "(() => { window.__lindoCsrf = null; window.__lindoIgnoreDomCsrf = true; window.__lindoCsrfCooldownUntil = 0; return true; })()" }),
                3,
            )
            .await;
            let _ = self.ensure_ready(true).await;
        }
    }

    /// 切网 / VPN / 系统代理切换实时自愈（由 macOS/iOS NWPathMonitor 或 Windows 代理监听驱动）：
    /// 更新连接池；保留服务端限流窗口和正在进行的人工验证，并在 5s 窗口内对同路由重复通知做合并。
    pub async fn on_network_changed(&self, app: &CoreHostHandle, native_signature: &str) {
        let (current_sig, watch_sig) =
            Self::compute_canonical_route_signature_and_watch_async().await;
        if !self.evaluate_native_network_changed_decision(
            native_signature,
            &watch_sig,
            &current_sig,
            now_epoch_ms(),
        ) {
            return;
        }
        self.execute_route_recycle(app, "network_changed_recycle").await;
    }

    pub(super) async fn on_polled_watch_changed(&self, app: &CoreHostHandle) {
        let (current_sig, _) = Self::compute_canonical_route_signature_and_watch_async().await;
        if !self.evaluate_route_recycle_decision("network_changed_recycle", &current_sig, now_epoch_ms()) {
            return;
        }
        self.execute_route_recycle(app, "network_changed_recycle").await;
    }

    /// 统一移动端/FFI 前后台切换恢复入口：
    /// - 同路由短暂停留（< 300s）绝不重置 HTTP/2 连接池与透明隧道；
    /// - 后台期间真实切网或长暂停（>= 300s）与 `nw_path_monitor` 在 5s 窗口内合并为至多 1 次重置。
    pub async fn handle_foreground_transition(
        &self,
        app: &CoreHostHandle,
        active: bool,
        now_ms: u64,
    ) {
        let (current_sig, watch_sig) =
            Self::compute_canonical_route_signature_and_watch_async().await;
        if active {
            self.inner.lock().unwrap().last_observed_watch_signature = watch_sig;
        }
        if let Some(reason) =
            self.note_foreground_state_and_decide_recycle(active, &current_sig, now_ms)
        {
            self.execute_route_recycle(app, reason).await;
        }
        if active {
            self.maybe_silent_near_expiry_refresh_on_foreground(app, now_ms)
                .await;
        }
    }

    pub(super) async fn maybe_silent_near_expiry_refresh_on_foreground(
        &self,
        app: &CoreHostHandle,
        now_ms: u64,
    ) {
        let has_authenticated_user = self.state.lock().unwrap().current_user.is_some()
            || self.inner.lock().unwrap().host_user_api_key.is_some();
        if !should_allow_proactive_prewarm(has_authenticated_user) {
            return;
        }
        let main_visible = self.is_main_window_visible(app);
        let (composer_open, typing_guard) = self.ui_typing_guard_state(now_ms);
        if typing_guard
            || resolve_proactive_cf_presentation(
                "near_expiry",
                has_authenticated_user,
                main_visible,
                composer_open,
            ) == VerifyPresentation::Silent
        {
            return;
        }
        let (verifying, login_open, initialized, recently_attempted) = {
            let rt = self.inner.lock().unwrap();
            let cooldown_active = rt
                .last_near_expiry_refresh_at
                .is_some_and(|at| at.elapsed() < Duration::from_secs(15 * 60));
            (rt.verifying, rt.login_window_open, rt.initialized, cooldown_active)
        };
        if !initialized || login_open || recently_attempted {
            return;
        }
        let cf_age_secs = self.cf_authority.lock().unwrap().age_secs(now_ms);
        let active_fg = self.active_fg_requests.load(Ordering::Acquire);
        if !crate::net_policy::should_trigger_near_expiry_silent_refresh(
            cf_age_secs,
            active_fg,
            verifying,
        ) {
            return;
        }
        // M1: Never hold `verify_lock` across the up-to-14s real `/about` network load;
        // otherwise a user tapping "去验证" or Login during the foreground refresh gets `try_lock()`
        // rejection (`Ok(false)`). Check availability briefly, stamp cooldown, then release the lock
        // so manual `site_verify` can set `rt.verifying = true` and preempt this background probe.
        {
            let Ok(_verify_check) = self.verify_lock.try_lock() else {
                return;
            };
            let mut rt = self.inner.lock().unwrap();
            if rt.verifying || rt.login_window_open {
                return;
            }
            rt.last_near_expiry_refresh_at = Some(Instant::now());
        }
        emit_diag(
            app,
            "INFO",
            "AUTH",
            "NearExpirySilentRefresh",
            "切回前台检测到 cf_clearance 临期，开始后台静默续期",
            Some(&format!("ageSecs={}", cf_age_secs.unwrap_or(0))),
        );
        // Must hit real `https://linux.do/about` over the network (`allow_synthetic_bootstrap = false`)
        // so Android/HarmonyOS actually reach Cloudflare instead of loading the 0-network synthetic
        // `/__lindo_bridge__` page. Always park the hidden frame afterwards unless a user-initiated
        // verify/login modal took over while `/about` was in flight.
        let refresh_res = self.ensure_ready_with_options(true, None, false).await;
        let preempted = {
            let rt = self.inner.lock().unwrap();
            rt.verifying || rt.login_window_open
        };
        if preempted {
            return;
        }
        if refresh_res.is_ok() {
            let _ = self
                .sync_cookies_from_webkit_verified_with_snapshot(false, false)
                .await;
        }
        let still_idle = {
            let rt = self.inner.lock().unwrap();
            !rt.verifying && !rt.login_window_open
        };
        if still_idle {
            Self::park_hidden_bridge_frame().await;
        }
    }

    pub(super) fn schedule_silent_reading_sync_wakeup(
        &self,
        app: &CoreHostHandle,
        delay_ms: u64,
    ) {
        if app.bridge_engine().is_none() {
            return;
        }
        let seq = self
            .silent_reading_sync_wakeup_seq
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        let clamped_ms = delay_ms.clamp(120, 35_000);
        let app_clone = app.clone();
        spawn_async(async move {
            tokio::time::sleep(Duration::from_millis(clamped_ms)).await;
            if let Some(eng) = app_clone.bridge_engine() {
                if eng.silent_reading_sync_wakeup_seq.load(Ordering::Acquire) == seq
                    && eng.pending_silent_reading_sync.load(Ordering::Acquire)
                {
                    eng.maybe_spawn_silent_reading_sync_refresh(&app_clone);
                }
            }
        });
    }

    pub(crate) fn extract_fresh_forum_clearance_from_cookies_val(
        cookies_val: &Value,
        excluded: &std::collections::HashSet<String>,
    ) -> Option<String> {
        let arr = cookies_val.get("cookies")?.as_array()?;
        let mut fresh_domain: Option<String> = None;
        let mut fresh_any: Option<String> = None;
        for item in arr {
            if item.get("name").and_then(Value::as_str) != Some("cf_clearance")
                || !Self::is_forum_clearance(item)
            {
                continue;
            }
            let Some(raw_val) = item.get("value").and_then(Value::as_str) else {
                continue;
            };
            let trimmed = raw_val.trim();
            if trimmed.is_empty() || excluded.contains(trimmed) {
                continue;
            }
            let host_only = item.get("hostOnly").and_then(Value::as_bool).unwrap_or(true);
            if !host_only {
                fresh_domain = Some(trimmed.to_string());
            }
            fresh_any = Some(trimmed.to_string());
        }
        fresh_domain.or(fresh_any)
    }

    /// Attempts a strictly non-destructive, single-flight, route-scoped silent `/challenge` clearance
    /// refresh in the hidden bridge WebView when `POST /topics/timings` hits a hard CF 403 challenge.
    ///
    /// Why `/challenge` (not `/about`):
    /// - On `linux.do`, normal `GET` pages (`/about`, `/latest.json`) often succeed HTTP 200 with
    ///   `cfCount=0`, never prompting Cloudflare to mint `cf_clearance`, while `POST /topics/timings`
    ///   is WAF-gated on a valid `cf_clearance`. Navigating `/challenge` lets Cloudflare's non-interactive
    ///   JS managed challenge complete automatically (~8–12s on cellular + ECH) and mint a fresh cookie.
    ///
    /// Hard safety invariants:
    /// - Only enters the 15-minute route cooldown on `Succeeded` or genuine `Exhausted` (interactive
    ///   Turnstile required, widget mounted, 22s timeout, or >6 foreground preemptions).
    /// - Foreground `Preempted` yields in <=200ms without burning the 15-minute cooldown, re-arms
    ///   `pending_silent_reading_sync`, and self-schedules a wake-up after a quiet-dwell pause.
    /// - Waits for a `SILENT_READING_SYNC_QUIET_DWELL_MS` (2.8s) foreground quiet window before
    ///   launching so rapid tab switches never collide with the ~10s challenge handshake.
    /// - NEVER sets `rt.bootstrap_challenged = true`, NEVER emits `lindo://cf-attention-needed`,
    ///   NEVER opens a visible verify modal, and NEVER poisons `cf_authority` or `stickyIp`.
    /// - Reads newly minted `cf_clearance` directly from raw browser cookies (bypassing `verified=false`
    ///   sticky-incumbent filtering), runs a single Stage-2 in-place clearance purge + reload ONLY if
    ///   Stage-1 reached `origin404`/`ready` unrotated due to an old GET-accepted cookie, and promotes
    ///   the new cookie ONLY after `/session/csrf.json` returns HTTP 200 JSON.
    pub(super) fn maybe_spawn_silent_reading_sync_refresh(&self, app: &CoreHostHandle) {
        let Some(engine) = app.bridge_engine() else {
            return;
        };
        let now_u64 = now_epoch_ms();
        let now_ms = now_u64 as i64;
        let has_authenticated_user = self.state.lock().unwrap().current_user.is_some()
            || self.inner.lock().unwrap().host_user_api_key.is_some();
        let active_fg = self.active_fg_requests.load(Ordering::Acquire);
        let last_fg_ms = self.last_fg_activity_ms.load(Ordering::Acquire);
        let quiet_dwell_rem_ms = if active_fg > 0 {
            SILENT_READING_SYNC_QUIET_DWELL_MS
        } else if last_fg_ms > 0 {
            SILENT_READING_SYNC_QUIET_DWELL_MS.saturating_sub(now_u64.saturating_sub(last_fg_ms))
        } else {
            0
        };
        let (composer_open, typing_guard) = self.ui_typing_guard_state(now_u64);
        let pending_conn = self.verify_coord.lock().unwrap().pending_connection().is_some();
        let (claimed, pending_after, next_wakeup_ms) = {
            let now = Instant::now();
            let rt = self.inner.lock().unwrap();
            let rate_rem_ms = rt
                .rate_limit_until
                .and_then(|u| u.checked_duration_since(now))
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let quiet_after_verify_rem_ms = rt
                .post_verify_bg_quiet_until
                .and_then(|u| u.checked_duration_since(now))
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            // Do NOT gate on `bg_challenge_until`: `note_timing_response` sets a 30s background
            // poll pause right before calling `maybe_spawn_silent_reading_sync_refresh`, so waiting
            // on `bg_challenge_until` previously self-blocked silent `/challenge` healing by 30s!
            let can_run_now = has_authenticated_user
                && active_fg == 0
                && quiet_dwell_rem_ms == 0
                && !composer_open
                && !typing_guard
                && !pending_conn
                && rt.initialized
                && !rt.verifying
                && !rt.login_window_open
                && !rt.recycle_in_flight
                && !rt.bootstrap_challenged
                && !rt.bridge_evicted_idle
                && rate_rem_ms == 0
                && quiet_after_verify_rem_ms == 0;
            let net_sig = rt.last_built_route_signature.clone();
            let mut st = rt.screentrack.lock().unwrap();
            let claimed_slot = st.try_claim_silent_refresh(&net_sig, now_ms, can_run_now);
            let preempt_rem_ms = st.remaining_silent_preempt_backoff_ms(&net_sig, now_ms);
            let wait_hint = quiet_dwell_rem_ms
                .max(preempt_rem_ms)
                .max(rate_rem_ms)
                .max(quiet_after_verify_rem_ms);
            let schedule_ms = if !claimed_slot && st.pending_silent_refresh {
                if wait_hint > 0 {
                    Some(wait_hint + 80)
                } else if typing_guard {
                    Some(VERIFY_TYPING_QUIET_GUARD_MS + 120)
                } else if active_fg > 0 || rt.recycle_in_flight {
                    Some(SILENT_READING_SYNC_QUIET_DWELL_MS + 120)
                } else {
                    None
                }
            } else {
                None
            };
            (claimed_slot, st.pending_silent_refresh, schedule_ms)
        };
        self.pending_silent_reading_sync
            .store(pending_after, Ordering::Release);
        if !claimed {
            if let Some(delay_ms) = next_wakeup_ms {
                self.schedule_silent_reading_sync_wakeup(app, delay_ms);
            }
            return;
        }
        let app_clone = app.clone();
        spawn_async(async move {
            engine.run_silent_reading_sync_refresh(&app_clone).await;
        });
    }

    pub(super) async fn run_silent_reading_sync_refresh(self: &Arc<Self>, app: &CoreHostHandle) {
        use crate::domains::screentrack::SilentRefreshOutcome;

        let start_session_gen = self.session_generation.load(Ordering::Acquire);
        struct SilentRefreshGuard<'a> {
            engine: &'a BridgeEngine,
            app: &'a CoreHostHandle,
            start_session_gen: u64,
            outcome: SilentRefreshOutcome,
        }
        impl Drop for SilentRefreshGuard<'_> {
            fn drop(&mut self) {
                lindo_ech::disarm_silent_challenge_strip();
                let same_session =
                    self.engine.session_generation.load(Ordering::Acquire) == self.start_session_gen;
                let now_ms = now_epoch_ms() as i64;
                let (pending_after, retry_wait_ms) = {
                    let mut rt = self.engine.inner.lock().unwrap();
                    rt.silent_reading_sync_active = false;
                    let net_sig = rt.last_built_route_signature.clone();
                    let mut st = rt.screentrack.lock().unwrap();
                    if !same_session {
                        st.silent_refresh_in_flight = false;
                        st.pending_silent_refresh = false;
                        (false, 0)
                    } else {
                        let _ =
                            st.finish_silent_refresh_with_outcome(self.outcome, &net_sig, now_ms);
                        let wait_ms = st.remaining_silent_preempt_backoff_ms(&net_sig, now_ms);
                        (st.pending_silent_refresh, wait_ms)
                    }
                };
                self.engine
                    .pending_silent_reading_sync
                    .store(pending_after, Ordering::Release);
                if pending_after {
                    let delay = retry_wait_ms.max(SILENT_READING_SYNC_QUIET_DWELL_MS) + 120;
                    self.engine
                        .schedule_silent_reading_sync_wakeup(self.app, delay);
                }
            }
        }
        let mut guard = SilentRefreshGuard {
            engine: self.as_ref(),
            app,
            start_session_gen,
            // Default to `Preempted` so early lock-contention / foreground bailouts never burn 15m cooldown.
            outcome: SilentRefreshOutcome::Preempted,
        };

        // Never hold `verify_lock` across network I/O; manual verify/login can always preempt.
        if self.verify_lock.try_lock().is_err() {
            return;
        }
        let start_route_gen = self.bootstrap_route_generation.load(Ordering::Acquire);

        self.cancel_active_message_bus_poll();
        let _nav_guard = self.nav_lock.write().await;

        let still_safe = {
            let mut rt = self.inner.lock().unwrap();
            let safe = self.active_fg_requests.load(Ordering::Acquire) == 0
                && !rt.verifying
                && !rt.login_window_open
                && !rt.recycle_in_flight
                && !rt.bootstrap_challenged
                && self.bootstrap_route_generation.load(Ordering::Acquire) == start_route_gen
                && self.session_generation.load(Ordering::Acquire) == start_session_gen;
            if safe {
                rt.silent_reading_sync_active = true;
            }
            safe
        };
        if !still_safe {
            return;
        }

        // Pre-warm `challenges.cloudflare.com` DNS+TLS in parallel on EchDirect routes.
        lindo_ech::prewarm_challenge_host();

        let _ = self
            .sync_cookies_from_webkit_verified_with_snapshot(false, false)
            .await;
        let mut pre_jar_cfs: std::collections::HashSet<String> = std::collections::HashSet::new();
        if let Some(cf) = self.current_cf_clearance() {
            let trimmed = cf.trim();
            if !trimmed.is_empty() {
                pre_jar_cfs.insert(trimmed.to_string());
            }
        }
        if let Ok(initial_cookies) =
            native_call("cookies", json!({ "checkClearance": true }), 4).await
        {
            if let Some(arr) = initial_cookies.get("cookies").and_then(Value::as_array) {
                for item in arr {
                    if item.get("name").and_then(Value::as_str) == Some("cf_clearance")
                        && Self::is_forum_clearance(item)
                    {
                        if let Some(v) = item.get("value").and_then(Value::as_str).map(str::trim) {
                            if !v.is_empty() {
                                pre_jar_cfs.insert(v.to_string());
                            }
                        }
                    }
                }
            }
        }
        let had_prev_cf = !pre_jar_cfs.is_empty();
        let ech_direct_active = is_ech_direct_gateway_active();

        let is_preempted_now = || -> bool {
            let rt = self.inner.lock().unwrap();
            rt.verifying
                || rt.login_window_open
                || self.active_fg_requests.load(Ordering::Acquire) > 0
                || self.bootstrap_route_generation.load(Ordering::Acquire) != start_route_gen
                || self.session_generation.load(Ordering::Acquire) != start_session_gen
        };
        if is_preempted_now() {
            guard.outcome = SilentRefreshOutcome::Preempted;
            return;
        }

        // Helper closure: verifies `/session/csrf.json` returns HTTP 200 JSON (non-challenge)
        // using the newly minted `cf_clearance` before declaring silent renewal succeeded.
        let csrf_owner = self.current_csrf_owner();
        let csrf_probe_js = format!(
            r#"(async () => {{
                const ctrl = new AbortController();
                const t = setTimeout(() => ctrl.abort(), 3000);
                try {{
                    const r = await fetch('https://linux.do/session/csrf.json', {{
                        method: 'GET',
                        credentials: 'include',
                        cache: 'no-store',
                        headers: {{ 'Accept': 'application/json', 'X-Requested-With': 'XMLHttpRequest', 'Discourse-Background': 'true' }},
                        signal: ctrl.signal
                    }});
                    const cf = (r.headers.get('cf-mitigated') || '').toLowerCase();
                    const txt = await r.text();
                    let csrf = '';
                    if (txt && txt.trim().startsWith('{{')) {{
                        try {{ csrf = String((JSON.parse(txt) || {{}}).csrf || ''); }} catch (_) {{}}
                    }}
                    if (!cf.includes('challenge') && r.status >= 200 && r.status < 300 && csrf.length > 0) {{
                        window.__lindoCsrfOwner = {owner};
                        window.__lindoCsrf = csrf;
                        window.__lindoIgnoreDomCsrf = false;
                        window.__lindoCsrfCooldownUntil = 0;
                        return {{ ok: true, csrf }};
                    }}
                    return {{ ok: false, status: r.status }};
                }} catch (_) {{
                    return {{ ok: false, status: 0 }};
                }} finally {{
                    clearTimeout(t);
                }}
            }})()"#,
            owner = json!(csrf_owner)
        );

        // Layer 1 (Primary): On-demand, zero-resident Cloudflare Turnstile Pre-Clearance on the
        // existing `https://linux.do` origin (works on BOTH ECH-direct and proxy/VPN routes without
        // navigating to `/challenge` or stripping CookieStore entries).
        let (cached_sitekey, origin_ready_now) = {
            let rt = self.inner.lock().unwrap();
            (rt.turnstile_sitekey.clone(), rt.origin_ready)
        };
        if let Some(sitekey) = cached_sitekey.filter(|_| origin_ready_now) {
            emit_diag(
                app,
                "INFO",
                "NETWORK",
                "ReadingSync",
                "阅读计数遇到站点质询，尝试按需 Turnstile Pre-Clearance 静默续期 cf_clearance",
                Some(&format!(
                    "hadCf={had_prev_cf} echDirect={ech_direct_active}"
                )),
            );
            let mount_js = format!(
                r#"(() => {{
                    if (location.origin !== 'https://linux.do') return {{ mounted: false }};
                    try {{
                        const quiet = document.getElementById('__lindo_bridge_quiet');
                        if (quiet) quiet.remove();
                        const prev = document.getElementById('__lindo_preclearance_host');
                        if (prev) prev.remove();
                        const prevSc = document.getElementById('__lindo_preclearance_script');
                        if (prevSc) prevSc.remove();
                        const host = document.createElement('div');
                        host.id = '__lindo_preclearance_host';
                        host.style.cssText = 'position:fixed;left:0;top:0;width:300px;height:65px;opacity:0.01;pointer-events:none;overflow:hidden;';
                        (document.body || document.documentElement).appendChild(host);
                        window.__lindoPreClearanceState = {{ status: 'pending', ts: Date.now() }};
                        const renderNow = () => {{
                            try {{
                                if (!window.turnstile || typeof window.turnstile.render !== 'function') {{
                                    window.__lindoPreClearanceState = {{ status: 'error', reason: 'api_missing', ts: Date.now() }};
                                    return;
                                }}
                                window.__lindoPreClearanceWidgetId = window.turnstile.render('#__lindo_preclearance_host', {{
                                    sitekey: {sitekey_json},
                                    appearance: 'interaction-only',
                                    'refresh-expired': 'never',
                                    'refresh-timeout': 'never',
                                    callback: () => {{ window.__lindoPreClearanceState = {{ status: 'token', ts: Date.now() }}; }},
                                    'error-callback': (e) => {{ window.__lindoPreClearanceState = {{ status: 'error', reason: String(e || 'error'), ts: Date.now() }}; }},
                                    'timeout-callback': () => {{ window.__lindoPreClearanceState = {{ status: 'timeout', ts: Date.now() }}; }},
                                    'unsupported-callback': () => {{ window.__lindoPreClearanceState = {{ status: 'unsupported', ts: Date.now() }}; }}
                                }});
                            }} catch (err) {{
                                window.__lindoPreClearanceState = {{ status: 'error', reason: String(err || 'render'), ts: Date.now() }};
                            }}
                        }};
                        if (window.turnstile && typeof window.turnstile.render === 'function') {{
                            renderNow();
                        }} else {{
                            window.__lindoPreClearanceReady = renderNow;
                            const sc = document.createElement('script');
                            sc.id = '__lindo_preclearance_script';
                            sc.src = 'https://challenges.cloudflare.com/turnstile/v0/api.js?onload=__lindoPreClearanceReady&render=explicit';
                            sc.async = true;
                            sc.defer = true;
                            sc.onerror = () => {{ window.__lindoPreClearanceState = {{ status: 'error', reason: 'script_load', ts: Date.now() }}; }};
                            (document.head || document.documentElement).appendChild(sc);
                        }}
                        return {{ mounted: true }};
                    }} catch (_) {{
                        return {{ mounted: false }};
                    }}
                }})()"#,
                sitekey_json = json!(sitekey)
            );
            let mounted = native_call("evaluate", json!({ "script": mount_js }), 3)
                .await
                .ok()
                .and_then(|v| v.get("mounted").and_then(Value::as_bool))
                .unwrap_or(false);
            if mounted {
                let pc_deadline = Instant::now() + Duration::from_millis(6_500);
                let mut token_seen_since: Option<Instant> = None;
                let mut pc_tick: u32 = 0;
                let mut pc_fresh_cf: Option<String> = None;
                let mut pc_preempted = false;
                while Instant::now() < pc_deadline {
                    if is_preempted_now() {
                        pc_preempted = true;
                        break;
                    }
                    let st_val = native_call(
                        "evaluate",
                        json!({ "script": "(() => window.__lindoPreClearanceState || { status: 'missing' })()" }),
                        2,
                    )
                    .await
                    .ok();
                    let status_str = st_val
                        .as_ref()
                        .and_then(|v| v.get("status").and_then(Value::as_str))
                        .unwrap_or("missing");
                    if status_str == "token" {
                        token_seen_since.get_or_insert_with(Instant::now);
                    }
                    if status_str == "token" || pc_tick % 2 == 1 {
                        let live_cookies =
                            native_call("cookies", json!({ "checkClearance": true }), 4)
                                .await
                                .ok();
                        let candidate_cf = live_cookies.as_ref().and_then(|v| {
                            Self::extract_fresh_forum_clearance_from_cookies_val(v, &pre_jar_cfs)
                        });
                        if let Some(fresh_cf) = candidate_cf {
                            let csrf_ok =
                                native_call("evaluate", json!({ "script": csrf_probe_js }), 4)
                                    .await
                                    .ok()
                                    .and_then(|v| v.get("ok")?.as_bool())
                                    .unwrap_or(false);
                            if csrf_ok {
                                pc_fresh_cf = Some(fresh_cf);
                                break;
                            }
                        }
                    }
                    if matches!(status_str, "error" | "timeout" | "unsupported" | "missing") {
                        break;
                    }
                    if token_seen_since
                        .is_some_and(|t| t.elapsed() >= Duration::from_millis(1_500))
                    {
                        break;
                    }
                    pc_tick = pc_tick.wrapping_add(1);
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                if pc_preempted {
                    guard.outcome = SilentRefreshOutcome::Preempted;
                    self.restore_quiet_bridge_after_silent_reading_sync().await;
                    drop(_nav_guard);
                    emit_diag(
                        app,
                        "INFO",
                        "NETWORK",
                        "ReadingSync",
                        "后台静默续期已极速礼让前台请求，将在安静阅读窗口自动重试",
                        Some(&format!(
                            "reason=preempted_preclearance hadPrevCf={had_prev_cf} echDirect={ech_direct_active}"
                        )),
                    );
                    return;
                }
                if let Some(ref fresh_cf) = pc_fresh_cf {
                    self.restore_quiet_bridge_after_silent_reading_sync().await;
                    let _ = self
                        .sync_cookies_from_webkit_verified_with_preferred(
                            false,
                            true,
                            Some(fresh_cf),
                        )
                        .await;
                    self.cf_authority
                        .lock()
                        .unwrap()
                        .commit_verified_clearance(fresh_cf, now_epoch_ms());
                    guard.outcome = SilentRefreshOutcome::Succeeded;
                    self.reset_reading_timings_backoff();
                    self.pending_silent_reading_sync
                        .store(false, Ordering::Release);
                    {
                        let mut rt = self.inner.lock().unwrap();
                        if !self
                            .bg_challenge_tracker
                            .lock()
                            .unwrap()
                            .has_unresolved_write_challenges()
                            && !self.verify_coord.lock().unwrap().has_unresolved_write_challenge()
                        {
                            rt.bg_challenge_until = None;
                        }
                    }
                    crate::net::engine_registry::reset_all_reading_sync_on_silent_recovery();
                    drop(_nav_guard);
                    let _ = app.emit("lindo://reading-sync-recovered", true);
                    emit_diag(
                        app,
                        "INFO",
                        "NETWORK",
                        "ReadingSync",
                        "后台 Turnstile Pre-Clearance 静默续期成功，已获取新 cf_clearance 并无感触发阅读计数补发",
                        Some(&format!(
                            "hadPrevCf={had_prev_cf} echDirect={ech_direct_active}"
                        )),
                    );
                    return;
                }
                // Tear down temporary widget cleanly before evaluating Layer-2 fallback.
                let _ = native_call(
                    "evaluate",
                    json!({ "script": "(() => { try { if (window.turnstile && window.__lindoPreClearanceWidgetId != null) window.turnstile.remove(window.__lindoPreClearanceWidgetId); } catch (_) {} try { document.getElementById('__lindo_preclearance_host')?.remove(); document.getElementById('__lindo_preclearance_script')?.remove(); } catch (_) {} delete window.__lindoPreClearanceState; delete window.__lindoPreClearanceWidgetId; return true; })()" }),
                    2,
                )
                .await;
            }
        }

        // Layer 2 (Fallback): Non-destructive invariant — NEVER delete or write `cf_clearance` in
        // CookieStore during silent background reading-sync refresh!
        // - When `EchDirect` gateway is active, arm a single-shot strip grant for `pre_jar_cfs`
        //   and navigate to `/__lindo_silent_challenge__` (`native-ech` rewrites to `/challenge`
        //   and strips ONLY the stale `pre_jar_cfs` on the initial GET, preserving any newly
        //   minted `cf_clearance` on challenge continuation/reload).
        // - When `EchDirect` is NOT active and `had_prev_cf` is true, bail out cleanly without
        //   navigating so existing healthy `cf_clearance` stays intact.
        // - When `EchDirect` is NOT active and `!had_prev_cf` (`cfCount == 0`), navigate `/challenge`.
        if !ech_direct_active && had_prev_cf {
            guard.outcome = SilentRefreshOutcome::Exhausted;
            self.restore_quiet_bridge_after_silent_reading_sync().await;
            drop(_nav_guard);
            emit_diag(
                app,
                "INFO",
                "NETWORK",
                "ReadingSync",
                "当前非直连通道且浏览器已有 cf_clearance，跳过后台静默刷新以保护现有票据",
                Some("echDirect=false hadCf=true"),
            );
            return;
        }
        let silent_challenge_url = if ech_direct_active {
            lindo_ech::arm_silent_challenge_strip(pre_jar_cfs.iter().cloned().collect());
            "https://linux.do/__lindo_silent_challenge__"
        } else {
            "https://linux.do/challenge"
        };

        emit_diag(
            app,
            "INFO",
            "NETWORK",
            "ReadingSync",
            "阅读计数遇到站点质询，尝试后台无损静默续期 cf_clearance",
            Some(&format!(
                "hadCf={had_prev_cf} echDirect={ech_direct_active}"
            )),
        );

        let build_probe_script = |nonce: &str| -> String {
            format!(
                r#"(() => {{
                    if (location.origin !== 'https://linux.do') return {{ state: 'leaving' }};
                    if (window.__lindoLeavingNonce === {nonce_json}) return {{ state: 'leaving' }};
                    if (location.pathname === '/__lindo_bridge__') return {{ state: 'leaving' }};
                    const probe = ({DESKTOP_VERIFY_PAGE_PROBE_JS})(document, {FORUM_DOCUMENT});
                    if (probe.challenge) {{
                        return {{ state: 'challenge', widget: probe.reason === 'widget' }};
                    }}
                    if (probe.origin404 || ((location.pathname === '/challenge' || location.pathname === '/__lindo_silent_challenge__') && document.readyState !== 'loading' &&
                        Boolean(document.querySelector('.page-not-found, .page-not-found-topics')))) {{
                        return {{ state: 'origin404' }};
                    }}
                    const page = ({FORUM_DOCUMENT})(document);
                    if (page.challenge) {{
                        const hasTurnstileWidget = !document.querySelector('#challenge-running, #challenge-stage') &&
                            Boolean(document.querySelector('.cf-turnstile, iframe[src^="https://challenges.cloudflare.com/"]'));
                        return {{ state: 'challenge', widget: hasTurnstileWidget }};
                    }}
                    if (document.readyState !== 'loading' && (probe.forum || page.forum || page.csrf ||
                        document.querySelector('header.d-header, #main-outlet, #d-splash'))) {{
                        return {{ state: 'ready', csrf: page.csrf, guest: page.guest, mbConfig: ({extract_mb}) }};
                    }}
                    return {{ state: 'waiting' }};
                }})()"#,
                extract_mb = super::message_bus::EXTRACT_MESSAGE_BUS_CONFIG_JS,
                nonce_json = json!(nonce),
            )
        };

        if is_preempted_now() {
            guard.outcome = SilentRefreshOutcome::Preempted;
            return;
        }

        let nav_nonce = self.next_nav_nonce();
        self.stamp_leaving_nonce(&nav_nonce).await;
        self.inner.lock().unwrap().origin_ready = false;
        if native_call(
            "navigate",
            json!({
                "url": silent_challenge_url,
                "backgroundBootstrap": true,
                "allowSyntheticBootstrap": false
            }),
            8,
        )
        .await
        .is_err()
        {
            guard.outcome = if is_preempted_now() {
                SilentRefreshOutcome::Preempted
            } else {
                SilentRefreshOutcome::Exhausted
            };
            self.inner.lock().unwrap().origin_ready = false;
            Self::park_hidden_bridge_frame().await;
            return;
        }

        tokio::time::sleep(Duration::from_millis(120)).await;
        let probe_script = build_probe_script(&nav_nonce);

        let deadline = Instant::now() + Duration::from_millis(12_000);
        let mut widget_seen_since: Option<Instant> = None;
        let mut origin_reached_since: Option<Instant> = None;
        let mut challenge_poll_ticks: u32 = 0;
        let mut abort_reason = "timeout";
        let mut verified_fresh_cf: Option<String> = None;
        guard.outcome = SilentRefreshOutcome::Exhausted;

        while Instant::now() < deadline {
            if is_preempted_now() {
                guard.outcome = SilentRefreshOutcome::Preempted;
                abort_reason = "preempted";
                break;
            }
            let st_obj = native_call("status", json!({}), 3).await.ok();
            let is_interactive = st_obj
                .as_ref()
                .and_then(|s| s.get("interactiveRequired")?.as_bool())
                .unwrap_or(false);
            if is_interactive {
                guard.outcome = SilentRefreshOutcome::Exhausted;
                abort_reason = "interactive_required";
                break;
            }
            let eval_state = native_call(
                "evaluate",
                json!({ "isolated": true, "script": probe_script }),
                3,
            )
            .await
            .ok();
            let raw_state = eval_state
                .as_ref()
                .and_then(|o| o.get("state").and_then(Value::as_str))
                .unwrap_or("leaving");
            let native_origin_404 = raw_state == "waiting"
                && st_obj.as_ref().is_some_and(|s| {
                    let doc_loading = s.get("loading").and_then(Value::as_bool).unwrap_or(false)
                        || s.get("documentPending").and_then(Value::as_bool).unwrap_or(false);
                    let mf_challenge = s
                        .get("mainFrameChallenge")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let origin_404_flag = s.get("origin404").and_then(Value::as_bool).unwrap_or(false);
                    let status_404 = s.get("mainFrameStatus").and_then(Value::as_i64) == Some(404);
                    !doc_loading && !mf_challenge && (origin_404_flag || status_404)
                });
            let state_str = if native_origin_404 {
                "origin404"
            } else {
                raw_state
            };
            if state_str == "challenge" {
                challenge_poll_ticks = challenge_poll_ticks.wrapping_add(1);
                if eval_state
                    .as_ref()
                    .and_then(|o| o.get("widget").and_then(Value::as_bool))
                    == Some(true)
                {
                    let first = *widget_seen_since.get_or_insert_with(Instant::now);
                    if first.elapsed() >= Duration::from_millis(900) {
                        guard.outcome = SilentRefreshOutcome::Exhausted;
                        abort_reason = "turnstile_widget";
                        break;
                    }
                } else {
                    widget_seen_since = None;
                }
                // Live CookieStore harvest during challenge: if `/cdn-cgi/challenge-platform/...`
                // already minted a brand-new `cf_clearance`, verify via `/session/csrf.json`
                // immediately without waiting for slow challenge page reloads.
                if challenge_poll_ticks % 4 == 0 {
                    let live_cookies =
                        native_call("cookies", json!({ "checkClearance": true }), 4)
                            .await
                            .ok();
                    let candidate_cf = live_cookies.as_ref().and_then(|v| {
                        Self::extract_fresh_forum_clearance_from_cookies_val(v, &pre_jar_cfs)
                    });
                    if let Some(fresh_cf) = candidate_cf {
                        let csrf_ok =
                            native_call("evaluate", json!({ "script": csrf_probe_js }), 4)
                                .await
                                .ok()
                                .and_then(|v| v.get("ok")?.as_bool())
                                .unwrap_or(false);
                        if csrf_ok {
                            verified_fresh_cf = Some(fresh_cf);
                            break;
                        }
                    }
                }
            } else if matches!(state_str, "origin404" | "ready") {
                let first_origin = *origin_reached_since.get_or_insert_with(Instant::now);
                let live_cookies = native_call("cookies", json!({ "checkClearance": true }), 4)
                    .await
                    .ok();
                let candidate_cf = live_cookies
                    .as_ref()
                    .and_then(|v| Self::extract_fresh_forum_clearance_from_cookies_val(v, &pre_jar_cfs));
                if let Some(fresh_cf) = candidate_cf {
                    let csrf_ok = native_call("evaluate", json!({ "script": csrf_probe_js }), 4)
                        .await
                        .ok()
                        .and_then(|v| v.get("ok")?.as_bool())
                        .unwrap_or(false);
                    if csrf_ok {
                        if state_str == "ready" {
                            if let Some(obj) = eval_state.as_ref() {
                                self.adopt_ready_bootstrap_document(obj).await;
                            }
                        }
                        verified_fresh_cf = Some(fresh_cf);
                        break;
                    }
                    guard.outcome = SilentRefreshOutcome::Exhausted;
                    abort_reason = "csrf_probe_failed";
                    break;
                }
                if first_origin.elapsed() >= Duration::from_millis(1_500) {
                    guard.outcome = SilentRefreshOutcome::Exhausted;
                    abort_reason = "no_new_cf_clearance";
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }

        // Fast-preemption invariant: if preempted by foreground traffic, verify/login modal, or
        // route/session switch, immediately mark `rt.origin_ready = false` (honest state!), park
        // the hidden bridge frame, and drop `_nav_guard` immediately (0ms yield, zero `/about` reload!).
        if guard.outcome == SilentRefreshOutcome::Preempted
            || (verified_fresh_cf.is_none() && is_preempted_now())
        {
            guard.outcome = SilentRefreshOutcome::Preempted;
            self.inner.lock().unwrap().origin_ready = false;
            Self::park_hidden_bridge_frame().await;
            drop(_nav_guard);
            emit_diag(
                app,
                "INFO",
                "NETWORK",
                "ReadingSync",
                "后台静默续期已极速礼让前台请求，将在安静阅读窗口自动重试",
                Some(&format!(
                    "reason={abort_reason} hadPrevCf={had_prev_cf} echDirect={ech_direct_active}"
                )),
            );
            return;
        }

        if let Some(ref fresh_cf) = verified_fresh_cf {
            self.restore_quiet_bridge_after_silent_reading_sync().await;
            let _ = self
                .sync_cookies_from_webkit_verified_with_preferred(false, true, Some(fresh_cf))
                .await;
            self.cf_authority
                .lock()
                .unwrap()
                .commit_verified_clearance(fresh_cf, now_epoch_ms());
            guard.outcome = SilentRefreshOutcome::Succeeded;
            self.reset_reading_timings_backoff();
            self.pending_silent_reading_sync.store(false, Ordering::Release);
            {
                let mut rt = self.inner.lock().unwrap();
                if !self.bg_challenge_tracker.lock().unwrap().has_unresolved_write_challenges()
                    && !self.verify_coord.lock().unwrap().has_unresolved_write_challenge()
                {
                    rt.bg_challenge_until = None;
                }
            }
            crate::net::engine_registry::reset_all_reading_sync_on_silent_recovery();
            drop(_nav_guard);
            let _ = app.emit("lindo://reading-sync-recovered", true);
            emit_diag(
                app,
                "INFO",
                "NETWORK",
                "ReadingSync",
                "后台静默过盾成功，已获取新 cf_clearance 并无感触发阅读计数补发",
                Some(&format!(
                    "hadPrevCf={had_prev_cf} echDirect={ech_direct_active}"
                )),
            );
            return;
        }

        // Interactive Turnstile required, no new cf_clearance, or timed out: restore quiet bridge
        // in-place (or leave `origin_ready = false` honestly if not on forum origin) without
        // touching `bootstrap_challenged`, `cf_authority`, or `stickyIp`.
        self.restore_quiet_bridge_after_silent_reading_sync().await;
        drop(_nav_guard);
        emit_diag(
            app,
            "INFO",
            "NETWORK",
            "ReadingSync",
            "后台静默续期未拿到新票据（需人工交互或超时），保持当前浏览并冷却 15 分钟",
            Some(&format!(
                "reason={abort_reason} hadPrevCf={had_prev_cf} echDirect={ech_direct_active}"
            )),
        );
    }

    async fn restore_quiet_bridge_after_silent_reading_sync(&self) {
        let preempted = {
            let rt = self.inner.lock().unwrap();
            rt.verifying
                || rt.login_window_open
                || self.active_fg_requests.load(Ordering::Acquire) > 0
        };
        if preempted {
            self.inner.lock().unwrap().origin_ready = false;
            Self::park_hidden_bridge_frame().await;
            return;
        }
        let owner_json = json!(self.current_csrf_owner());
        let fb_json = json!(self.matching_verified_csrf().unwrap_or_default());
        let restore_js = format!(
            "(() => {{ if (location.origin !== 'https://linux.do') return 'wrong_origin'; try {{ window.stop(); }} catch (_) {{}} {quiet_bus} try {{ history.replaceState(null, '', '/__lindo_bridge__'); }} catch (_) {{}} try {{ if (document && document.documentElement) {{ document.documentElement.innerHTML = '<head><meta name=\"lindo-bridge-document\" content=\"1\"><style id=\"__lindo_bridge_quiet\">*{{animation:none!important;transition:none!important;}}</style><title>LinDo Bridge</title></head><body></body>'; }} }} catch (_) {{}} const fb = {fb_json}; if (fb) {{ window.__lindoCsrfOwner = {owner_json}; window.__lindoCsrf = fb; }} window.__lindoIgnoreDomCsrf = true; window.__lindoCsrfCooldownUntil = 0; window.__lindoCsrfPromise = null; return 'ok'; }})()",
            quiet_bus = QUIET_DISCOURSE_MESSAGE_BUS_JS,
            fb_json = fb_json,
            owner_json = owner_json,
        );
        let restored_in_place = native_call("evaluate", json!({ "script": restore_js }), 3)
            .await
            .ok()
            .and_then(|v| v.as_str().map(|s| s == "ok"))
            .unwrap_or(false);
        Self::park_hidden_bridge_frame().await;
        let mut rt = self.inner.lock().unwrap();
        if !rt.verifying
            && !rt.login_window_open
            && self.active_fg_requests.load(Ordering::Acquire) == 0
            && restored_in_place
        {
            rt.origin_ready = true;
            rt.bootstrap_challenged = false;
        } else {
            rt.origin_ready = false;
        }
    }

    pub async fn on_ech_mode_switched(&self, app: &CoreHostHandle) {
        self.bootstrap_route_generation.fetch_add(1, Ordering::AcqRel);
        let prev_snap = crate::ech_desktop::current_snapshot();
        let mode_pref = self
            .state
            .lock()
            .unwrap()
            .preferences
            .ech_routing_mode
            .clone();
        let mode = crate::ech_desktop::EchRoutingMode::from_pref(&mode_pref);
        crate::ech_desktop::set_host_managed_mode(mode);
        crate::ech_desktop::notify_network_route_changed();
        let ech_snap = tokio::task::spawn_blocking(move || crate::ech_desktop::reconcile_with_mode(mode))
            .await
            .unwrap_or_else(|_| crate::ech_desktop::current_snapshot());
        crate::ech_desktop::notify_ui_ech_updated(app, &ech_snap);
        let exit_changed = prev_snap.active != ech_snap.active
            || (!prev_snap.sticky_ip.is_empty() && prev_snap.sticky_ip != ech_snap.sticky_ip);
        if let Ok(_guard) = self.verify_lock.try_lock() {
            self.reset_network_route_state(exit_changed);
        }
        let (new_route_sig, _) = Self::compute_canonical_route_signature_and_watch_async().await;
        {
            let mut rt = self.inner.lock().unwrap();
            rt.last_built_route_signature = new_route_sig;
            rt.last_route_rebuild_at_ms = now_epoch_ms();
        }
        self.emit_challenge_loop_hint_if_changed(app);
        emit_diag(
            app,
            "INFO",
            "NET",
            "EchModeSwitched",
            "网络加速模式已实时生效，已清理连接池并重绑代理通道",
            Some(&ech_snap.diag_line),
        );
        let should_refresh_live_bridge = self.active_fg_requests.load(Ordering::Relaxed) == 0
            && self
                .inner
                .lock()
                .map(|mut rt| rt.refresh_on_route_change(Instant::now()))
                .unwrap_or(false);
        if should_refresh_live_bridge {
            let _ = native_call(
                "evaluate",
                json!({ "script": "(() => { window.__lindoCsrf = null; window.__lindoIgnoreDomCsrf = true; window.__lindoCsrfCooldownUntil = 0; return true; })()" }),
                3,
            )
            .await;
            let _ = self.ensure_ready(true).await;
        }
    }

    pub(super) fn is_main_window_visible(&self, app: &CoreHostHandle) -> bool {
        let doc_vis = self
            .inner
            .lock()
            .map(|rt| rt.ui_document_visible)
            .unwrap_or(true);
        let win_vis = app.is_main_window_visible();
        doc_vis && win_vis
    }

    pub(super) fn ui_typing_guard_state(&self, now_ms: u64) -> (bool, bool) {
        let (composer_open, ime_composing, last_typing_ms) = self
            .inner
            .lock()
            .map(|rt| {
                (
                    rt.ui_composer_open,
                    rt.ui_ime_composing,
                    rt.ui_last_typing_at_ms,
                )
            })
            .unwrap_or((false, false, 0));
        let recent_draft_ms = self
            .state
            .lock()
            .ok()
            .and_then(|st| st.drafts.values().map(|d| d.updated_at.max(0) as u64).max())
            .unwrap_or(0);
        let latest_typing_ms = last_typing_ms.max(recent_draft_ms);
        let actively_typing = ime_composing
            || (latest_typing_ms > 0
                && now_ms.saturating_sub(latest_typing_ms) < VERIFY_TYPING_QUIET_GUARD_MS);
        (composer_open, actively_typing)
    }

    pub fn handle_ui_activity_event(&self, app: &CoreHostHandle, payload: UiActivityEventPayload) {
        let now_ms = now_epoch_ms();
        let (
            composer_just_opened,
            composer_just_closed,
            window_just_became_visible,
            has_pending_interactive,
            already_notified_attention,
            is_verifying,
            boot_challenged,
        ) = {
            let mut rt = self.inner.lock().unwrap();
            let prev_composer = rt.ui_composer_open;
            let prev_visible = rt.ui_document_visible;
            if let Some(co) = payload.composer_open {
                rt.ui_composer_open = co;
            }
            if let Some(ime) = payload.ime_composing {
                rt.ui_ime_composing = ime;
            }
            if payload.typing_active == Some(true) {
                rt.ui_last_typing_at_ms = now_ms;
            }
            if let Some(vis) = payload.window_visible {
                rt.ui_document_visible = vis;
            }
            (
                !prev_composer && rt.ui_composer_open,
                prev_composer && !rt.ui_composer_open,
                !prev_visible && rt.ui_document_visible,
                rt.pending_interactive_challenge,
                rt.cf_attention_notified,
                rt.verifying,
                rt.bootstrap_challenged,
            )
        };

        let _ = boot_challenged;
        if composer_just_opened {
            if has_pending_interactive || already_notified_attention {
                self.inner.lock().unwrap().cf_attention_notified = true;
                let _ = app.emit("lindo://cf-attention-needed", true);
            }
        } else if composer_just_closed || window_just_became_visible {
            if has_pending_interactive && !is_verifying {
                let _ = app.emit("lindo://cf-attention-needed", true);
            }
            if !is_verifying && self.pending_silent_reading_sync.load(Ordering::Acquire) {
                self.schedule_silent_reading_sync_wakeup(
                    app,
                    SILENT_READING_SYNC_QUIET_DWELL_MS + 120,
                );
            }
        }
    }

    pub(super) async fn sweep_auth_cookies(&self, clear_all: bool, preferred_t: Option<&str>) {
        let _ = native_call(
            "sweepAuthCookies",
            json!({
                "mode": if clear_all { "clear" } else { "dedupe" },
                "preferredT": preferred_t.unwrap_or("")
            }),
            8,
        )
        .await;
    }


    pub(super) async fn ensure_ready(&self, force_reload: bool) -> Result<(), String> {
        self.ensure_ready_with_ticket(force_reload, None).await
    }

    pub(super) fn has_ready_origin(&self) -> bool {
        let rt = self.inner.lock().unwrap();
        rt.verifying || (rt.initialized && (rt.origin_ready || rt.bootstrap_challenged) &&
            rt.last_seeded_token != "__unseeded__")
    }

    pub(super) fn queue_bootstrap(&self, explicit_retry: bool, is_background: bool) -> BootstrapTicket {
        self.queue_bootstrap_with_options(explicit_retry, is_background, true)
    }

    pub(super) fn queue_bootstrap_with_options(
        &self,
        explicit_retry: bool,
        is_background: bool,
        allow_synthetic: bool,
    ) -> BootstrapTicket {
        let key = self.bootstrap_key();
        (
            key,
            self.bootstrap_flights.join_with_lane(
                key,
                explicit_retry,
                is_background,
                allow_synthetic,
                Instant::now(),
            ),
        )
    }

    pub(super) async fn ensure_ready_with_ticket(&self, force_reload: bool, ticket: Option<BootstrapTicket>) -> Result<(), String> {
        self.ensure_ready_with_options(force_reload, ticket, true).await
    }

    pub(super) async fn ensure_ready_with_options(
        &self,
        force_reload: bool,
        ticket: Option<BootstrapTicket>,
        allow_synthetic_bootstrap: bool,
    ) -> Result<(), String> {
        if self.verify_coord.lock().unwrap().pending_connection().is_some() {
            return Err(FORUM_CONNECTION_PENDING.into());
        }
        if !force_reload && allow_synthetic_bootstrap && self.has_ready_origin() {
            return Ok(());
        }
        let (key, flight) = ticket.unwrap_or_else(|| {
            self.queue_bootstrap_with_options(force_reload, false, allow_synthetic_bootstrap)
        });
        let round = flight.result.get_or_init(|| async {
            let result = self
                .bootstrap_once_with_options(force_reload, key, allow_synthetic_bootstrap)
                .await;
            BootstrapResult { finished_at: Instant::now(), result }
        }).await;
        if self.bootstrap_key() != key {
            return Err("网络或会话已切换，请重试".into());
        }
        round.result.clone()
    }

    pub(super) fn bootstrap_key(&self) -> BootstrapKey {
        (
            self.session_generation.load(Ordering::Acquire),
            self.bootstrap_route_generation.load(Ordering::Acquire),
        )
    }

    // WebView2 keeps the same local gateway for the process lifetime. If Windows
    // proxy settings changed since a failed document load, rebind that gateway
    // before the next navigation instead of waiting for the 15/45s watcher.
    #[cfg(windows)]
    pub(super) fn sync_windows_navigation_route(&self) {
        if lindo_ech::current_gateway_port() == 0 { return; } // init configures the first WebView
        let pref = self.state.lock().unwrap().preferences.ech_routing_mode.clone();
        let previous = crate::ech_desktop::current_snapshot();
        let current = crate::ech_desktop::refresh_status_snapshot(&pref);
        if previous.active != current.active || previous.http_proxy != current.http_proxy ||
            previous.proxy_or_vpn_active != current.proxy_or_vpn_active
        {
            if let Some(app) = global_core_host() {
                crate::ech_desktop::notify_ui_ech_updated(app, &current);
                emit_diag(app, "INFO", "NET", "NavigationRoute", "已同步系统网络变更", None);
            }
        }
    }

    pub(super) async fn init_browser(&self) -> Result<(), String> {
        native_call("init", json!({}), 10).await?;
        self.refresh_clearance_once(
            Self::startup_bridge_ua(),
            || async {
                let timeout = crate::platform_bridge::COOKIE_OPERATION_SECS;
                native_call("clearForumClearance", json!({}), timeout).await?;
                native_call("cookies", json!({ "checkClearance": true }), timeout).await
            },
            save_state,
        ).await;
        self.inner.lock().unwrap().initialized = true;
        Ok(())
    }

    pub(super) async fn startup_bridge_ua() -> String {
        // WebView2 may not have a script context on its first about:blank frame.
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            if let Ok(status) = native_call("status", json!({}), 3).await {
                let ua = status["bridgeUa"].as_str().unwrap_or_default().trim();
                if !ua.is_empty() && ua != "null" && ua != "undefined" {
                    return ua.to_owned();
                }
            }
        }
        String::new()
    }

    pub(super) async fn refresh_clearance_once<F>(
        &self,
        read_ua: impl std::future::Future<Output = String>,
        refresh: impl Fn() -> F,
        persist: impl FnOnce(&PersistedState),
    ) where F: std::future::Future<Output = Result<Value, String>> {
        // Warmup, login, account replacement and the web panel can race at startup.
        // Check the UA before any of them can seed the browser's previous clearance.
        self.startup_clearance.get_or_init(|| async {
            let version = crate::network_memory::build_id();
            let ua = read_ua.await;
            if !ua.is_empty() {
                if let Some(major) = crate::net_policy::parse_chromium_major_from_ua(&ua) {
                    lindo_ech::set_browser_major_version(major);
                }
                self.inner.lock().unwrap().bridge_ua = ua.clone();
            }
            // Build changes invalidate routing hints, but do not prove a live browser
            // clearance is stale. In particular the first migration has no version stamp.
            let ua_changed = {
                let st = self.state.lock().unwrap();
                !ua.is_empty() && !st.last_bridge_ua.trim().is_empty() && st.last_bridge_ua.trim() != ua
            };
            if ua_changed {
                self.cf_authority.lock().unwrap().reset();
                {
                    let mut st = self.state.lock().unwrap();
                    st.raw_cookies = st.raw_cookies.split(';').map(str::trim)
                        .filter(|pair| !pair.is_empty() && !pair.starts_with("cf_clearance="))
                        .collect::<Vec<_>>().join("; ");
                    st.cf_clearance_updated_at_ms = 0;
                }
                // Each WebView2 operation has a 6s deadline. Allow both plus scheduling slack,
                // with one bounded retry before navigation, never after a new ticket can be issued.
                let budget = Duration::from_secs(2 * crate::platform_bridge::COOKIE_OPERATION_SECS + 2);
                let confirmed = tokio::time::timeout(budget, async {
                    for _ in 0..2 {
                        if let Ok(snapshot) = refresh().await {
                            if snapshot["cookies"].as_array().is_some_and(|items|
                                !items.iter().any(Self::is_forum_clearance)) {
                                return true;
                            }
                        }
                    }
                    false
                }).await.unwrap_or(false);
                if !confirmed {
                    log::warn!("Startup cookie cleanup not confirmed, retrying next launch");
                    return;
                }
                log::info!("Startup forum clearance refreshed for {version}");
            }
            let mut st = self.state.lock().unwrap();
            if st.last_clearance_version != version || (!ua.is_empty() && st.last_bridge_ua != ua) {
                st.last_clearance_version = version;
                if !ua.is_empty() {
                    st.last_bridge_ua = ua;
                }
                persist(&st);
            }
        }).await;
    }

    pub(super) fn is_forum_clearance(cookie: &Value) -> bool {
        crate::platform_bridge::is_forum_clearance(
            cookie["name"].as_str().unwrap_or_default(),
            cookie["domain"].as_str().unwrap_or_default(),
        )
    }

    pub(super) async fn bootstrap_once_with_options(
        &self,
        force_reload: bool,
        key: BootstrapKey,
        allow_synthetic_bootstrap: bool,
    ) -> Result<(), String> {
        let _guard = self.bootstrap_lock.lock().await;
        if self.bootstrap_key() != key {
            return Err("网络或会话已切换，请重试".into());
        }
        if self.verify_coord.lock().unwrap().pending_connection().is_some() {
            return Err(FORUM_CONNECTION_PENDING.into());
        }
        {
            let rt = self.inner.lock().unwrap();
            if rt.verifying {
                return Ok(());
            }
            if !force_reload && rt.initialized && (rt.origin_ready || rt.bootstrap_challenged) && rt.last_seeded_token != "__unseeded__" {
                return Ok(());
            }
        }
        let need_init = {
            let rt = self.inner.lock().unwrap();
            !rt.initialized
        };
        if need_init {
            if !crate::ech_desktop::is_host_managed() {
                let ech_mode = {
                    let st = self.state.lock().unwrap();
                    crate::ech_desktop::EchRoutingMode::from_pref(&st.preferences.ech_routing_mode)
                };
                let ech_snap = tokio::task::spawn_blocking(move || {
                    crate::ech_desktop::reconcile_with_mode(ech_mode)
                })
                .await
                .unwrap_or_else(|_| crate::ech_desktop::current_snapshot());
                if let Some(app) = global_core_host() {
                    crate::ech_desktop::notify_ui_ech_updated(app, &ech_snap);
                }
            }
            self.init_browser().await?;
        }
        #[cfg(windows)]
        if !need_init && !force_reload {
            self.sync_windows_navigation_route();
        }
        self.seed_session_verified(need_init || force_reload).await?;

        // A matching URL alone also matches a stalled navigation or HTTP error page.
        if !self.inner.lock().unwrap().verifying {
            let _nav_guard = self.nav_lock.write().await;
            if self.inner.lock().unwrap().verifying { return Ok(()); }
            {
                let mut rt = self.inner.lock().unwrap();
                rt.origin_ready = false;
                rt.bridge_evicted_idle = false;
                rt.bootstrap_challenged = false;
            }
            let nav_nonce = self.next_nav_nonce();
            self.stamp_leaving_nonce(&nav_nonce).await;
            // Always keep `backgroundBootstrap: true` so Windows WebView2 `HIDDEN_BOOTSTRAP_ONLY`
            // stays enabled, and pass `allowSyntheticBootstrap` separately so mobile hosts know
            // whether synthetic `/__lindo_bridge__` is allowed or a real network `/about` fetch
            // is required (e.g. near-expiry silent clearance refresh).
            native_call(
                "navigate",
                json!({
                    "url": "https://linux.do/about",
                    "backgroundBootstrap": true,
                    "allowSyntheticBootstrap": allow_synthetic_bootstrap
                }),
                10,
            )
            .await?;
            tokio::time::sleep(Duration::from_millis(80)).await;
            let synthetic_path_guard = if allow_synthetic_bootstrap {
                ""
            } else {
                "if (location.pathname === '/__lindo_bridge__') return { state: 'waiting' };"
            };
            let synthetic_dom_selector = if allow_synthetic_bootstrap {
                r#"header.d-header, #main-outlet, #d-splash, meta[name="lindo-bridge-document"]"#
            } else {
                "header.d-header, #main-outlet, #d-splash"
            };
            let boot_probe_script = format!(
                r#"(() => {{
                    if (location.origin !== 'https://linux.do') return {{ state: 'waiting' }};
                    if (window.__lindoLeavingNonce === {nonce_json}) return {{ state: 'waiting' }};
                    {synthetic_path_guard}
                    const page = ({FORUM_DOCUMENT})(document);
                    if (page.challenge) {{
                        const hasTurnstileWidget = !document.querySelector('#challenge-running, #challenge-stage') &&
                            Boolean(document.querySelector('.cf-turnstile, iframe[src^="https://challenges.cloudflare.com/"]'));
                        return {{ state: 'challenge', widget: hasTurnstileWidget }};
                    }}
                    if (document.readyState !== 'loading' && (page.forum || page.csrf ||
                        document.querySelector('{synthetic_dom_selector}'))) {{
                        return {{state:'ready', csrf:page.csrf, guest:page.guest, mbConfig: ({extract_mb})}};
                    }}
                    return {{ state: 'waiting' }};
                }})()"#,
                extract_mb = super::message_bus::EXTRACT_MESSAGE_BUS_CONFIG_JS,
                nonce_json = json!(nav_nonce),
                synthetic_path_guard = synthetic_path_guard,
                synthetic_dom_selector = synthetic_dom_selector,
            );
            let deadline = Instant::now() + Duration::from_secs(14);
            let mut challenge_seen_since: Option<Instant> = None;
            while Instant::now() < deadline {
                if self.bootstrap_key() != key {
                    return Err("网络或会话已切换，请重试".into());
                }
                if self.inner.lock().unwrap().verifying {
                    break;
                }
                let st_obj = native_call("status", json!({}), 5).await.ok();
                if let Some(error) = st_obj.as_ref().and_then(bootstrap_navigation_error) {
                    if let Some(app) = global_core_host() {
                        emit_diag(app, "WARN", "NET", "BootstrapNavigation", "站点主文档导航失败", Some(error));
                    }
                    return Err(format!("站点连接失败：{error}"));
                }
                let is_loading = st_obj
                    .as_ref()
                    .and_then(|s| s.get("loading")?.as_bool())
                    .unwrap_or(false);
                let is_interactive = st_obj
                    .as_ref()
                    .and_then(|s| s.get("interactiveRequired")?.as_bool())
                    .unwrap_or(false);
                if !is_loading && !is_interactive {
                    let status = st_obj.as_ref().and_then(|s| s.get("mainFrameStatus")?.as_u64());
                    let challenged = st_obj.as_ref().is_some_and(|s| s["mainFrameChallenge"] == true ||
                        s["observedMainFrameChallenge"] == true);
                    if let Some(code @ 500..=599) = status.filter(|_| !challenged) {
                        return Err(format!("站点暂时不可用（HTTP {code}），请稍后重试"));
                    }
                }

                let boot_state = native_call(
                    "evaluate",
                    json!({
                        "isolated": true,
                        "script": boot_probe_script
                    }),
                    5,
                )
                .await
                .ok();

                if let Some(ref obj) = boot_state {
                    match obj.get("state").and_then(|v| v.as_str()) {
                        Some("ready") => {
                            self.adopt_ready_bootstrap_document(obj).await;
                            break;
                        }
                        Some("challenge") => {
                            let first_at = *challenge_seen_since.get_or_insert_with(Instant::now);
                            let has_widget = obj.get("widget").and_then(|v| v.as_bool()).unwrap_or(false);
                            let wait_budget_ms = if has_widget {
                                BOOTSTRAP_VISIBLE_WIDGET_CHALLENGE_WAIT_MS
                            } else {
                                BOOTSTRAP_NON_INTERACTIVE_CHALLENGE_WAIT_MS
                            };
                            // Give non-interactive JS subframes up to 3.0s to auto-pass while exiting within 0.9s
                            // once an interactive Turnstile widget is already mounted in the hidden bridge WebView.
                            if is_interactive
                                || (!is_loading
                                    && first_at.elapsed() >= Duration::from_millis(wait_budget_ms))
                            {
                                let should_emit_attention = {
                                    let mut rt = self.inner.lock().unwrap();
                                    rt.origin_ready = false;
                                    rt.bootstrap_challenged = true;
                                    // P1-2: the first request re-probe waits a full interval after the budget.
                                    rt.bootstrap_recheck_at = Some(Instant::now());
                                    if !rt.cf_attention_notified {
                                        rt.cf_attention_notified = true;
                                        true
                                    } else {
                                        false
                                    }
                                };
                                if should_emit_attention {
                                    if let Some(app) = global_core_host() {
                                        let _ = app.emit("lindo://cf-attention-needed", true);
                                    }
                                }
                                // P1-2: the hidden WebView keeps running the managed challenge after we stop
                                // waiting. Only an interactive Turnstile needs the user; a JS challenge is
                                // re-checked in the background so it never stays "challenged" by accident.
                                if !is_interactive && !has_widget {
                                    Self::schedule_bootstrap_challenge_rechecks(key);
                                }
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                tokio::time::sleep(Duration::from_millis(90)).await;
            }
        }
        let rt = self.inner.lock().unwrap();
        if !rt.origin_ready && !rt.bootstrap_challenged && !rt.verifying {
            return Err("站点连接尚未恢复，请稍后重试".to_string());
        }
        Ok(())
    }

    pub(super) fn is_pure_host_user_api_key_session(&self) -> bool {
        let has_api_key = self.inner.lock().unwrap().host_user_api_key.is_some();
        if !has_api_key {
            return false;
        }
        let raw = self.state.lock().unwrap().raw_cookies.clone();
        !Self::parse_cookie_map(&raw)
            .get("_t")
            .is_some_and(|t| !t.trim().is_empty() && t != "demo_session_token")
    }

    /// Adopts a hidden-bridge document that reached the forum (`state:'ready'` from the bootstrap
    /// probe): installs the CSRF token, neutralizes the SPA, parks the frame and marks the origin ready.
    /// Caller holds `nav_lock` for writing.
    pub(super) async fn adopt_ready_bootstrap_document(&self, obj: &Value) {
        let tok_val = obj.get("csrf").and_then(|v| v.as_str()).unwrap_or("");
        let unauth_bootstrap_mismatch = obj["guest"] == true
            && self.state.lock().unwrap().current_user.is_some()
            && !self.is_pure_host_user_api_key_session();
        if unauth_bootstrap_mismatch {
            // Cold-start WKHTTPCookieStore propagation race: `/about` loaded before `_t` flushed to Networking XPC.
            // Re-verify & flush `_t` now and discard anonymous DOM CSRF so the first API call runs authenticated!
            let _ = self.seed_session_verified(true).await;
        }
        let fallback_csrf = if unauth_bootstrap_mismatch {
            String::new()
        } else {
            self.matching_verified_csrf().unwrap_or_default()
        };
        let eff_tok = if unauth_bootstrap_mismatch {
            ""
        } else if !tok_val.is_empty() {
            tok_val
        } else {
            fallback_csrf.as_str()
        };
        let csrf_owner = self.current_csrf_owner();
        if let Some(mb_cfg) = obj.get("mbConfig").filter(|v| !v.is_null()) {
            self.apply_dom_message_bus_config(mb_cfg);
        }
        let quiet_js = format!(
            "(() => {{ if ({tok}.length > 0) {{ window.__lindoCsrfOwner = {owner}; window.__lindoCsrf = {tok}; window.__lindoIgnoreDomCsrf = false; window.__lindoCsrfCooldownUntil = 0; }} else if ({clear}) {{ window.__lindoCsrf = null; window.__lindoIgnoreDomCsrf = true; }} try {{ const sp = document.getElementById('d-splash'); if (sp) sp.remove(); }} catch (_) {{}} {neutralize} return true; }})()",
            tok = json!(eff_tok),
            owner = json!(csrf_owner),
            clear = unauth_bootstrap_mismatch,
            neutralize = NEUTRALIZE_HIDDEN_BRIDGE_DOCUMENT_JS,
        );
        let _ = native_call("evaluate", json!({ "script": quiet_js }), 4).await;
        Self::park_hidden_bridge_frame().await;
        let ready_route_sig = Self::compute_canonical_route_signature_and_watch_async().await.0;
        let mut rt = self.inner.lock().unwrap();
        rt.origin_ready = true;
        rt.bootstrap_challenged = false;
        rt.last_built_route_signature = ready_route_sig;
    }

    /// P1-2: re-probes the parked hidden bridge document after `/about` was declared challenged.
    /// A non-interactive managed challenge keeps running in the hidden WebView and usually lands on
    /// the real `/about` page (with a fresh `cf_clearance`) a few seconds after the 3 s budget.
    /// No navigation is issued: this only reads the current document and, when it is a clean forum
    /// page, adopts it exactly like `bootstrap_once` would. Returns true when the challenge was cleared.
    pub(super) async fn recheck_bootstrap_challenge(&self) -> bool {
        {
            let mut rt = self.inner.lock().unwrap();
            let now = Instant::now();
            if !rt.initialized
                || !bootstrap_recheck_due(rt.bootstrap_challenged, rt.verifying, rt.login_window_open, rt.bootstrap_recheck_at, now)
            {
                return false;
            }
            rt.bootstrap_recheck_at = Some(now);
        }
        // Never race a bootstrap, a verify window or an in-flight navigation: skip and let the
        // next request / scheduled tick try again.
        let Ok(_boot) = self.bootstrap_lock.try_lock() else { return false };
        let Ok(_nav) = self.nav_lock.try_write() else { return false };
        let key = self.bootstrap_key();
        let probe_script = format!(
            r#"(() => {{
                if (location.origin !== 'https://linux.do') return {{ state: 'waiting' }};
                if (location.pathname === '/__lindo_bridge__') return {{ state: 'waiting' }};
                if (window.__lindoLeavingNonce) return {{ state: 'waiting' }};
                if (document.readyState === 'loading') return {{ state: 'waiting' }};
                const page = ({FORUM_DOCUMENT})(document);
                if (page.challenge) return {{ state: 'challenge' }};
                if (page.forum || page.csrf ||
                    document.querySelector('header.d-header, #main-outlet, #d-splash')) {{
                    return {{ state: 'ready', csrf: page.csrf, guest: page.guest, mbConfig: ({extract_mb}) }};
                }}
                return {{ state: 'waiting' }};
            }})()"#,
            extract_mb = super::message_bus::EXTRACT_MESSAGE_BUS_CONFIG_JS,
        );
        let probe = native_call("evaluate", json!({ "isolated": true, "script": probe_script }), 4)
            .await
            .ok();
        let Some(obj) = probe.filter(|v| v["state"] == "ready") else { return false };
        {
            let rt = self.inner.lock().unwrap();
            if self.bootstrap_key() != key || !rt.bootstrap_challenged || rt.verifying || rt.login_window_open {
                return false;
            }
        }
        self.adopt_ready_bootstrap_document(&obj).await;
        let clear_banner = {
            let mut rt = self.inner.lock().unwrap();
            let fg_challenge_active = rt.fg_challenge_until.is_some_and(|until| until > Instant::now());
            let unresolved_writes = self.verify_coord.lock().unwrap().has_unresolved_write_challenge();
            if rt.cf_attention_notified && !fg_challenge_active && !unresolved_writes && !rt.pending_interactive_challenge {
                rt.cf_attention_notified = false;
                true
            } else {
                false
            }
        };
        if let Some(app) = global_core_host() {
            if clear_banner {
                let _ = app.emit("lindo://cf-attention-needed", false);
            }
            emit_diag(app, "INFO", "NETWORK", "Bootstrap", "后台站点挑战已自动通过，恢复连接",
                Some(&format!("bannerCleared={clear_banner}")));
        }
        true
    }

    /// P1-2: bounded background re-checks (+5 s, +12 s) after a non-interactive bootstrap challenge,
    /// so views blocked by the local synthetic challenge recover without a user-initiated request.
    pub(super) fn schedule_bootstrap_challenge_rechecks(key: BootstrapKey) {
        let Some(app) = global_core_host().cloned() else { return };
        let Some(engine) = app.bridge_engine() else { return };
        spawn_async(async move {
            let mut elapsed_ms = 0u64;
            for at_ms in BOOTSTRAP_CHALLENGE_BACKGROUND_RECHECKS_MS {
                tokio::time::sleep(Duration::from_millis(at_ms.saturating_sub(elapsed_ms))).await;
                elapsed_ms = at_ms;
                if engine.bootstrap_key() != key || !engine.inner.lock().unwrap().bootstrap_challenged {
                    return;
                }
                if engine.recheck_bootstrap_challenge().await {
                    // Let views that already rendered the local challenge reload themselves, unless a
                    // real foreground challenge / write still keeps the banner up (then it stays owned
                    // by that flow and must not be reported as verified).
                    if !engine.inner.lock().unwrap().cf_attention_notified {
                        let _ = app.emit(
                            "lindo://verified",
                            json!({
                                "refreshBlocked": true,
                                "silent": false,
                                "autoReplaying": false
                            }),
                        );
                    }
                    return;
                }
            }
        });
    }

}
