// @contract
// Owned state:    MessageBusPolicyState (pure dynamic endpoint validation, circuit-breaker, CF/429 backoff, wire parser)
// Inputs/Events:  apply_discovered_config, can_poll_now, record_poll_outcome, on_verify_passed, on_network_changed, on_session_changed
// Forbidden:      blocking I/O, OS calls, escalating MessageBus challenges to foreground verify modals or sticky-IP rotation
// Log tag:        [net.message_bus]
// Targeted test:  cargo test --manifest-path crates/lindo-core/Cargo.toml --locked --test message_bus_bdd

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const MESSAGE_BUS_MIN_EVENT_GAP_MS: i64 = 1_500;
pub const MESSAGE_BUS_EMPTY_GAP_MS: i64 = 3_000;
pub const MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS: [i64; 3] = [60_000, 180_000, 600_000];
pub const MESSAGE_BUS_TRANSPORT_BACKOFF_STEPS_MS: [i64; 3] = [20_000, 60_000, 180_000];
pub const MESSAGE_BUS_CHALLENGE_SUSPEND_THRESHOLD: u32 = 3;
pub const MESSAGE_BUS_TRANSPORT_SUSPEND_THRESHOLD: u32 = 3;
pub const MESSAGE_BUS_DISCOVERY_COOLDOWN_MS: i64 = 30 * 60 * 1_000;
pub const MESSAGE_BUS_DISCOVERY_RETRY_COOLDOWN_MS: i64 = 25_000;
pub const MESSAGE_BUS_DISCOVERY_RETRY_STEPS_MS: [i64; 4] = [25_000, 60_000, 180_000, 30 * 60 * 1_000];
pub const MESSAGE_BUS_DISCOVERY_CHALLENGE_COOLDOWN_MS: i64 = 120_000;
pub const MESSAGE_BUS_AUTH_REFRESH_COOLDOWN_MS: i64 = 30 * 60 * 1_000;
pub const MESSAGE_BUS_NOTIFICATION_ECHO_WINDOW_MS: i64 = 6_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationPushAction {
    Actionable,
    SuppressSelfEcho,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationPushSummary {
    pub unread_notifications: u64,
    pub unread_high_priority_notifications: u64,
    pub all_unread_notifications_count: u64,
    pub unread_private_messages: u64,
    pub new_personal_messages_notifications_count: u64,
    pub grouped_unread_total: u64,
    pub grouped_unread_entries: Vec<(String, u64)>,
    pub last_notification_id: Option<i64>,
    pub last_notification_unread: bool,
    pub recent: Vec<(i64, bool)>,
}

impl NotificationPushSummary {
    pub fn is_all_zero_unread(&self) -> bool {
        self.unread_notifications == 0
            && self.unread_high_priority_notifications == 0
            && self.all_unread_notifications_count == 0
            && self.unread_private_messages == 0
            && self.new_personal_messages_notifications_count == 0
            && self.grouped_unread_total == 0
            && !self.last_notification_unread
            && self.recent.iter().all(|&(_, is_read)| is_read)
    }

    pub fn head_notification_id(&self) -> Option<i64> {
        self.last_notification_id
            .or_else(|| self.recent.first().map(|&(id, _)| id))
    }

    pub fn has_new_id_or_recent_since(&self, prev: &Self) -> bool {
        match (prev.head_notification_id(), self.head_notification_id()) {
            (Some(old_id), Some(new_id)) if new_id != old_id => return true,
            (None, Some(_)) => return true,
            _ => {}
        }
        if !self.recent.is_empty() {
            if prev.recent.is_empty() {
                return true;
            }
            if self.recent.first().map(|&(id, _)| id) != prev.recent.first().map(|&(id, _)| id) {
                return true;
            }
            for &(id, _) in &self.recent {
                if !prev.recent.iter().any(|&(old_id, _)| old_id == id) {
                    return true;
                }
            }
        }
        false
    }
}

fn read_optional_non_negative_count(
    obj: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<u64>, ()> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            if let Some(u) = v.as_u64() {
                Ok(Some(u))
            } else if let Some(i) = v.as_i64() {
                if i >= 0 {
                    Ok(Some(i as u64))
                } else {
                    Err(())
                }
            } else {
                Err(())
            }
        }
    }
}

/// Parses Discourse `/notification/{uid}` MessageBus payloads into a normalized semantic summary.
/// Returns `None` for non-object or unknown/malformed payloads lacking all standard unread counters
/// so the caller can Fail-Open (with bounded 6s duplicate debounce).
pub fn parse_notification_push_summary(data: &Value) -> Option<NotificationPushSummary> {
    let obj = data.as_object()?;
    let c_unread = read_optional_non_negative_count(obj, "unread_notifications").ok()?;
    let c_hp =
        read_optional_non_negative_count(obj, "unread_high_priority_notifications").ok()?;
    let c_all = read_optional_non_negative_count(obj, "all_unread_notifications_count").ok()?;
    let c_pm = read_optional_non_negative_count(obj, "unread_private_messages").ok()?;
    let c_new_pm =
        read_optional_non_negative_count(obj, "new_personal_messages_notifications_count").ok()?;

    if c_unread.is_none()
        && c_hp.is_none()
        && c_all.is_none()
        && c_pm.is_none()
        && c_new_pm.is_none()
    {
        return None;
    }

    let mut grouped_unread_total = 0u64;
    let mut grouped_unread_entries = Vec::new();
    if let Some(Value::Object(gmap)) = obj.get("grouped_unread_notifications") {
        for (k, v) in gmap {
            let cnt = v
                .as_u64()
                .or_else(|| v.as_i64().filter(|&n| n >= 0).map(|n| n as u64))?;
            if cnt > 0 {
                grouped_unread_total = grouped_unread_total.saturating_add(cnt);
                grouped_unread_entries.push((k.clone(), cnt));
            }
        }
        grouped_unread_entries.sort_by(|a, b| a.0.cmp(&b.0));
    }

    let (last_notification_id, last_notification_unread) = match obj.get("last_notification") {
        Some(Value::Object(ln)) => {
            let inner = ln
                .get("notification")
                .and_then(Value::as_object)
                .unwrap_or(ln);
            let id = inner.get("id").and_then(Value::as_i64).filter(|&v| v > 0);
            let unread = inner.get("read").and_then(Value::as_bool) == Some(false);
            (id, unread)
        }
        _ => (None, false),
    };

    let mut recent = Vec::new();
    if let Some(Value::Array(arr)) = obj.get("recent") {
        for entry in arr.iter().take(20) {
            if let Some(pair) = entry.as_array() {
                if let Some(id) = pair.first().and_then(Value::as_i64).filter(|&v| v > 0) {
                    let is_read = pair.get(1).and_then(Value::as_bool).unwrap_or(true);
                    recent.push((id, is_read));
                }
            } else if let Some(eobj) = entry.as_object() {
                if let Some(id) = eobj.get("id").and_then(Value::as_i64).filter(|&v| v > 0) {
                    let is_read = eobj.get("read").and_then(Value::as_bool).unwrap_or(true);
                    recent.push((id, is_read));
                }
            } else if let Some(id) = entry.as_i64().filter(|&v| v > 0) {
                recent.push((id, true));
            }
        }
    }

    Some(NotificationPushSummary {
        unread_notifications: c_unread.unwrap_or(0),
        unread_high_priority_notifications: c_hp.unwrap_or(0),
        all_unread_notifications_count: c_all.unwrap_or(0),
        unread_private_messages: c_pm.unwrap_or(0),
        new_personal_messages_notifications_count: c_new_pm.unwrap_or(0),
        grouped_unread_total,
        grouped_unread_entries,
        last_notification_id,
        last_notification_unread,
        recent,
    })
}

#[derive(Debug, Clone)]
struct ObservedNotificationFrame {
    channel: String,
    summary: NotificationPushSummary,
    handled_at_ms: i64,
}

#[derive(Debug, Clone)]
struct ObservedUnknownNotificationFrame {
    channel: String,
    payload: Value,
    handled_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageBusEndpoint {
    /// Canonical base URL without trailing slash (e.g. `"https://linux.do"` or `"https://ping.linux.do"`).
    pub base_url: String,
    /// True when the polling endpoint lives on a separate origin from `https://linux.do`
    /// and must authenticate via `X-Shared-Session-Key` with `credentials: "omit"` and CORS-safe headers only.
    pub cross_origin: bool,
}

/// Validates a host against Lindo's strict Discourse/Linux.do trust boundary
/// (identical to `native-ech::proxy::should_mitm_host`) to prevent SSRF or credential leakage.
pub fn is_allowed_message_bus_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() || h.contains('/') || h.contains('@') || h.contains(':') || h.contains(' ') {
        return false;
    }
    h == "linux.do"
        || h.ends_with(".linux.do")
        || h == "ldstatic.com"
        || h.ends_with(".ldstatic.com")
        || h == "idcflare.com"
        || h.ends_with(".idcflare.com")
}

/// Validates and normalizes Discourse's `long_polling_base_url` setting / HTML metadata.
/// Returns `None` for untrusted hosts, non-HTTPS URLs, URLs with userinfo/query/fragment, or malformed values.
pub fn validate_message_bus_base_url(raw: &str) -> Option<MessageBusEndpoint> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Some(MessageBusEndpoint {
            base_url: "https://linux.do".to_string(),
            cross_origin: false,
        });
    }
    // Reject protocol-relative or relative paths other than "/"
    let rest = trimmed.strip_prefix("https://")?;
    if rest.is_empty() || rest.contains('?') || rest.contains('#') || rest.contains('@') || rest.contains('\\') {
        return None;
    }
    let (host_part, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if !is_allowed_message_bus_host(host_part) {
        return None;
    }
    let host_lower = host_part.trim().to_ascii_lowercase();
    let canonical_host = if host_lower == "www.linux.do" {
        "linux.do".to_string()
    } else {
        host_lower
    };
    let clean_path = path_part.trim_end_matches('/');
    if clean_path.contains("..") {
        return None;
    }
    let cross_origin = canonical_host != "linux.do";
    Some(MessageBusEndpoint {
        base_url: format!("https://{canonical_host}{clean_path}"),
        cross_origin,
    })
}

/// Validates a full MessageBus poll URL (`{allowed_origin}/.../message-bus/{client_id}/poll...`)
/// so the isolated bridge transport never accepts arbitrary URLs.
pub fn is_allowed_message_bus_poll_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    let Some((host_part, after_host)) = rest.split_once('/') else {
        return false;
    };
    if !is_allowed_message_bus_host(host_part) {
        return false;
    }
    let path_only = after_host
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    path_only.starts_with("message-bus/")
        || path_only.contains("/message-bus/")
}

/// Parses Discourse MessageBus responses in EITHER:
/// 1. Plain JSON array (`[{"channel":...,"message_id":...,"data":...}]`), OR
/// 2. Chunked MessageBus framing separated by `\r\n|\r\n` or `\n|\n` (when proxies ignore `Dont-Chunk: true`).
/// Returns `Err` for non-JSON / HTML / Cloudflare interstitial bodies.
pub fn parse_message_bus_response_body(body: &str) -> Result<Vec<Value>, &'static str> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('<') {
        return Err("html_response");
    }
    if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(trimmed) {
        return Ok(arr);
    }
    // Chunked Discourse MessageBus frames are separated by a line containing only `|`.
    let normalized = trimmed.replace("\r\n", "\n");
    let mut out = Vec::new();
    let mut parsed_any_chunk = false;
    for chunk in normalized.split("\n|\n") {
        let part = chunk.trim().trim_matches('|').trim();
        if part.is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(part) {
            Ok(Value::Array(arr)) => {
                parsed_any_chunk = true;
                out.extend(arr);
            }
            _ => return Err("invalid_chunk_json"),
        }
    }
    if parsed_any_chunk {
        Ok(out)
    } else {
        Err("invalid_json_array")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageBusDispatchDecision {
    Allowed {
        base_url: String,
        cross_origin: bool,
        shared_session_key: Option<String>,
    },
    Backoff {
        wait_ms: i64,
        reason: &'static str,
    },
    Disabled {
        reason: &'static str,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageBusPollOutcome {
    /// HTTP 200 valid payload; `had_messages` true when at least one non-status event arrived.
    Success { had_messages: bool },
    /// Non-challenge 404 / 405 / 410 (server does not expose MessageBus on this URL).
    UnsupportedEndpoint,
    /// Cloudflare challenge (403/429 cf-mitigated or challenge HTML) or 429 rate-limit.
    ChallengeOrRateLimit { retry_after_ms: Option<i64> },
    /// 401/403 non-challenge auth denial (e.g., expired `X-Shared-Session-Key`).
    AuthRejected,
    /// Network / CORS / DNS / timeout / 5xx failure.
    TransportError,
    /// Local pause (verifying / global rate-limit / idle bridge / cancelled by route recycle).
    LocalDefer { wait_ms: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageBusNextStep {
    pub next_delay_ms: i64,
    pub suspended: bool,
    pub endpoint_unsupported: bool,
    pub needs_key_refresh: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MessageBusPolicyState {
    pub endpoint: Option<MessageBusEndpoint>,
    pub shared_session_key: Option<String>,
    pub shared_session_key_owner: String,
    pub endpoint_unsupported: bool,
    pub challenge_suspended: bool,
    pub transport_suspended: bool,
    pub auth_suspended: bool,
    pub live_confirmed: bool,
    pub consecutive_challenges: u32,
    pub consecutive_transport_errors: u32,
    pub backoff_until_ms: i64,
    pub last_discovery_attempt_ms: i64,
    last_discovery_cooldown_ms: i64,
    discovery_transient_failures: u32,
    pub last_auth_refresh_ms: i64,
    last_local_notifications_activity_ms: i64,
    local_notifications_in_flight: u32,
    last_local_mark_read_ms: i64,
    local_mark_read_in_flight: u32,
    last_notification_frame: Option<ObservedNotificationFrame>,
    last_unknown_notification_frame: Option<ObservedUnknownNotificationFrame>,
}

impl MessageBusPolicyState {
    /// Applies dynamically discovered Discourse HTML config (`long_polling_base_url` + `<meta name="shared_session_key">`).
    /// Never overwrites an already-supported endpoint with an untrusted URL.
    pub fn apply_discovered_config(
        &mut self,
        raw_base_url: Option<&str>,
        raw_shared_key: Option<&str>,
        owner: &str,
        now_ms: i64,
    ) -> bool {
        let norm_owner = owner.trim().to_ascii_lowercase();
        if !norm_owner.is_empty()
            && !self.shared_session_key_owner.is_empty()
            && self.shared_session_key_owner != norm_owner
        {
            self.on_session_changed();
        }
        let mut changed = false;
        if let Some(raw_url) = raw_base_url {
            if let Some(parsed) = validate_message_bus_base_url(raw_url) {
                let endpoint_changed = self.endpoint.as_ref() != Some(&parsed);
                if endpoint_changed {
                    self.endpoint = Some(parsed);
                    self.endpoint_unsupported = false;
                    self.challenge_suspended = false;
                    self.transport_suspended = false;
                    self.auth_suspended = false;
                    self.consecutive_challenges = 0;
                    self.consecutive_transport_errors = 0;
                    self.backoff_until_ms = 0;
                    changed = true;
                }
            }
        }
        if let Some(key) = raw_shared_key.map(str::trim).filter(|k| !k.is_empty()) {
            if self.shared_session_key.as_deref() != Some(key)
                || self.shared_session_key_owner != norm_owner
            {
                self.shared_session_key = Some(key.to_string());
                self.shared_session_key_owner = norm_owner;
                self.auth_suspended = false;
                if self.backoff_until_ms > now_ms && self.consecutive_challenges == 0 {
                    self.backoff_until_ms = 0;
                }
                changed = true;
            }
        }
        let needs_cross_origin_key = self
            .endpoint
            .as_ref()
            .is_some_and(|e| e.cross_origin)
            && self.shared_session_key.is_none();
        if self.endpoint.is_some() && !needs_cross_origin_key {
            self.last_discovery_cooldown_ms = MESSAGE_BUS_DISCOVERY_COOLDOWN_MS;
            self.discovery_transient_failures = 0;
        }
        changed
    }

    pub fn can_attempt_discovery(&self, now_ms: i64) -> bool {
        if self.endpoint_unsupported
            || self.challenge_suspended
            || self.transport_suspended
            || self.auth_suspended
        {
            return false;
        }
        let needs_cross_origin_key = self
            .endpoint
            .as_ref()
            .is_some_and(|e| e.cross_origin)
            && self.shared_session_key.is_none();
        if self.endpoint.is_some() && !needs_cross_origin_key {
            return false;
        }
        let cooldown = if self.last_discovery_cooldown_ms > 0 {
            self.last_discovery_cooldown_ms
        } else {
            MESSAGE_BUS_DISCOVERY_COOLDOWN_MS
        };
        self.last_discovery_attempt_ms == 0
            || now_ms.saturating_sub(self.last_discovery_attempt_ms) >= cooldown
    }

    pub fn mark_discovery_attempted(&mut self, now_ms: i64) {
        self.last_discovery_attempt_ms = now_ms;
        self.last_discovery_cooldown_ms = MESSAGE_BUS_DISCOVERY_COOLDOWN_MS;
    }

    /// Shortens the retry cooldown when an initial `/about` HTML discovery attempt fails transiently
    /// (e.g., cold-start synthetic bridge timeout or navigation abort) so MessageBus self-heals
    /// with escalating steps (`25s -> 60s -> 180s -> 30m`) instead of either locking out for 30 min
    /// on a single cold-start blip or polling `/about` indefinitely every 25s.
    /// If `/about` was challenged by Cloudflare, increments `consecutive_challenges`, backs off
    /// `120s`, and suspends discovery after 3 consecutive challenges until `on_verify_passed()`.
    pub fn note_discovery_incomplete(&mut self, challenged: bool, now_ms: i64) {
        self.last_discovery_attempt_ms = now_ms;
        if challenged {
            self.consecutive_challenges = self.consecutive_challenges.saturating_add(1);
            if self.consecutive_challenges >= MESSAGE_BUS_CHALLENGE_SUSPEND_THRESHOLD {
                self.challenge_suspended = true;
                self.backoff_until_ms =
                    now_ms.saturating_add(MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS[2]);
            }
            self.last_discovery_cooldown_ms = MESSAGE_BUS_DISCOVERY_CHALLENGE_COOLDOWN_MS;
        } else {
            let step_idx = (self.discovery_transient_failures as usize)
                .min(MESSAGE_BUS_DISCOVERY_RETRY_STEPS_MS.len() - 1);
            self.discovery_transient_failures = self.discovery_transient_failures.saturating_add(1);
            self.last_discovery_cooldown_ms = MESSAGE_BUS_DISCOVERY_RETRY_STEPS_MS[step_idx];
        }
    }

    pub fn can_poll_now(&self, owner: &str, now_ms: i64) -> MessageBusDispatchDecision {
        let norm_owner = owner.trim().to_ascii_lowercase();
        if norm_owner.is_empty() {
            return MessageBusDispatchDecision::Disabled { reason: "logged_out" };
        }
        if self.endpoint_unsupported {
            return MessageBusDispatchDecision::Disabled {
                reason: "endpoint_unsupported",
            };
        }
        if self.challenge_suspended {
            return MessageBusDispatchDecision::Disabled {
                reason: "challenge_suspended",
            };
        }
        if self.transport_suspended {
            return MessageBusDispatchDecision::Disabled {
                reason: "transport_suspended",
            };
        }
        if self.auth_suspended {
            return MessageBusDispatchDecision::Disabled {
                reason: "auth_suspended",
            };
        }
        let Some(ep) = self.endpoint.as_ref() else {
            return MessageBusDispatchDecision::Disabled {
                reason: "undiscovered",
            };
        };
        if ep.cross_origin {
            let valid_key = self
                .shared_session_key
                .as_ref()
                .filter(|k| !k.is_empty() && self.shared_session_key_owner == norm_owner);
            if valid_key.is_none() {
                return MessageBusDispatchDecision::Disabled {
                    reason: "missing_shared_session_key",
                };
            }
        }
        if self.backoff_until_ms > now_ms {
            return MessageBusDispatchDecision::Backoff {
                wait_ms: self.backoff_until_ms - now_ms,
                reason: "backoff_active",
            };
        }
        MessageBusDispatchDecision::Allowed {
            base_url: ep.base_url.clone(),
            cross_origin: ep.cross_origin,
            shared_session_key: if ep.cross_origin {
                self.shared_session_key.clone()
            } else {
                None
            },
        }
    }

    pub fn record_poll_outcome(
        &mut self,
        outcome: MessageBusPollOutcome,
        now_ms: i64,
    ) -> MessageBusNextStep {
        match outcome {
            MessageBusPollOutcome::Success { had_messages } => {
                self.live_confirmed = true;
                self.consecutive_challenges = 0;
                self.consecutive_transport_errors = 0;
                self.challenge_suspended = false;
                self.transport_suspended = false;
                self.auth_suspended = false;
                self.backoff_until_ms = 0;
                let gap = if had_messages {
                    MESSAGE_BUS_MIN_EVENT_GAP_MS
                } else {
                    MESSAGE_BUS_EMPTY_GAP_MS
                };
                MessageBusNextStep {
                    next_delay_ms: gap,
                    suspended: false,
                    endpoint_unsupported: false,
                    needs_key_refresh: false,
                }
            }
            MessageBusPollOutcome::UnsupportedEndpoint => {
                self.live_confirmed = false;
                self.endpoint_unsupported = true;
                self.backoff_until_ms = 0;
                MessageBusNextStep {
                    next_delay_ms: 0,
                    suspended: true,
                    endpoint_unsupported: true,
                    needs_key_refresh: false,
                }
            }
            MessageBusPollOutcome::ChallengeOrRateLimit { retry_after_ms } => {
                self.live_confirmed = false;
                self.consecutive_challenges = self.consecutive_challenges.saturating_add(1);
                if self.consecutive_challenges >= MESSAGE_BUS_CHALLENGE_SUSPEND_THRESHOLD {
                    self.challenge_suspended = true;
                    let wait = retry_after_ms
                        .unwrap_or(MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS[2])
                        .max(MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS[2]);
                    self.backoff_until_ms = now_ms.saturating_add(wait);
                    return MessageBusNextStep {
                        next_delay_ms: wait,
                        suspended: true,
                        endpoint_unsupported: false,
                        needs_key_refresh: false,
                    };
                }
                let idx = (self.consecutive_challenges.saturating_sub(1) as usize)
                    .min(MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS.len() - 1);
                let wait = retry_after_ms
                    .unwrap_or(0)
                    .max(MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS[idx]);
                self.backoff_until_ms = now_ms.saturating_add(wait);
                MessageBusNextStep {
                    next_delay_ms: wait,
                    suspended: false,
                    endpoint_unsupported: false,
                    needs_key_refresh: false,
                }
            }
            MessageBusPollOutcome::AuthRejected => {
                self.live_confirmed = false;
                self.shared_session_key = None;
                let can_refresh = self.last_auth_refresh_ms == 0
                    || now_ms.saturating_sub(self.last_auth_refresh_ms)
                        >= MESSAGE_BUS_AUTH_REFRESH_COOLDOWN_MS;
                if can_refresh {
                    self.last_auth_refresh_ms = now_ms;
                    self.last_discovery_attempt_ms = 0;
                    self.backoff_until_ms = now_ms.saturating_add(60_000);
                    MessageBusNextStep {
                        next_delay_ms: 60_000,
                        suspended: false,
                        endpoint_unsupported: false,
                        needs_key_refresh: true,
                    }
                } else {
                    self.auth_suspended = true;
                    MessageBusNextStep {
                        next_delay_ms: 0,
                        suspended: true,
                        endpoint_unsupported: false,
                        needs_key_refresh: false,
                    }
                }
            }
            MessageBusPollOutcome::TransportError => {
                self.live_confirmed = false;
                self.consecutive_transport_errors =
                    self.consecutive_transport_errors.saturating_add(1);
                if self.consecutive_transport_errors >= MESSAGE_BUS_TRANSPORT_SUSPEND_THRESHOLD {
                    self.transport_suspended = true;
                    let wait = MESSAGE_BUS_TRANSPORT_BACKOFF_STEPS_MS[2];
                    self.backoff_until_ms = now_ms.saturating_add(wait);
                    return MessageBusNextStep {
                        next_delay_ms: wait,
                        suspended: true,
                        endpoint_unsupported: false,
                        needs_key_refresh: false,
                    };
                }
                let idx = (self.consecutive_transport_errors.saturating_sub(1) as usize)
                    .min(MESSAGE_BUS_TRANSPORT_BACKOFF_STEPS_MS.len() - 1);
                let wait = MESSAGE_BUS_TRANSPORT_BACKOFF_STEPS_MS[idx];
                self.backoff_until_ms = now_ms.saturating_add(wait);
                MessageBusNextStep {
                    next_delay_ms: wait,
                    suspended: false,
                    endpoint_unsupported: false,
                    needs_key_refresh: false,
                }
            }
            MessageBusPollOutcome::LocalDefer { wait_ms } => {
                let clamped = wait_ms.clamp(1_500, 180_000);
                MessageBusNextStep {
                    next_delay_ms: clamped,
                    suspended: false,
                    endpoint_unsupported: false,
                    needs_key_refresh: false,
                }
            }
        }
    }

    pub fn on_verify_passed(&mut self) {
        self.challenge_suspended = false;
        self.consecutive_challenges = 0;
        self.backoff_until_ms = 0;
        if self.endpoint.is_none() || self.shared_session_key.is_none() {
            self.last_discovery_attempt_ms = 0;
            self.last_discovery_cooldown_ms = 0;
            self.discovery_transient_failures = 0;
        }
    }

    pub fn on_network_changed(&mut self) -> bool {
        let was_suspended = self.challenge_suspended || self.transport_suspended;
        self.challenge_suspended = false;
        self.transport_suspended = false;
        self.consecutive_challenges = 0;
        self.consecutive_transport_errors = 0;
        self.backoff_until_ms = 0;
        self.live_confirmed = false;
        if self.endpoint.is_none() {
            self.last_discovery_attempt_ms = 0;
            self.last_discovery_cooldown_ms = 0;
            self.discovery_transient_failures = 0;
        }
        was_suspended
    }

    pub fn on_session_changed(&mut self) {
        self.shared_session_key = None;
        self.shared_session_key_owner.clear();
        self.endpoint_unsupported = false;
        self.challenge_suspended = false;
        self.transport_suspended = false;
        self.auth_suspended = false;
        self.live_confirmed = false;
        self.consecutive_challenges = 0;
        self.consecutive_transport_errors = 0;
        self.backoff_until_ms = 0;
        self.last_discovery_attempt_ms = 0;
        self.last_discovery_cooldown_ms = 0;
        self.discovery_transient_failures = 0;
        self.last_auth_refresh_ms = 0;
        self.last_local_notifications_activity_ms = 0;
        self.local_notifications_in_flight = 0;
        self.last_local_mark_read_ms = 0;
        self.local_mark_read_in_flight = 0;
        self.last_notification_frame = None;
        self.last_unknown_notification_frame = None;
    }

    /// Records local notification activity (`fetch_notifications_page` first page or
    /// `mark_notifications_read`) so self-echo `/notification/{uid}` frames pushed by Discourse
    /// within `MESSAGE_BUS_NOTIFICATION_ECHO_WINDOW_MS` (6,000ms) are suppressed cleanly.
    pub fn note_local_notifications_activity(&mut self, now_ms: i64, in_flight: bool) {
        self.note_local_notifications_op(now_ms, in_flight, true);
    }

    pub(crate) fn note_local_notifications_op(
        &mut self,
        now_ms: i64,
        in_flight: bool,
        can_clear_unread: bool,
    ) {
        if in_flight {
            self.last_local_notifications_activity_ms = now_ms;
            self.local_notifications_in_flight =
                self.local_notifications_in_flight.saturating_add(1);
            if can_clear_unread {
                self.last_local_mark_read_ms = now_ms;
                self.local_mark_read_in_flight =
                    self.local_mark_read_in_flight.saturating_add(1);
            }
        } else {
            self.local_notifications_in_flight =
                self.local_notifications_in_flight.saturating_sub(1);
            if can_clear_unread {
                self.local_mark_read_in_flight =
                    self.local_mark_read_in_flight.saturating_sub(1);
                self.last_local_mark_read_ms = now_ms;
                self.last_local_notifications_activity_ms = now_ms;
            } else {
                let unread_arrived_since_dispatch =
                    self.last_notification_frame.as_ref().is_some_and(|f| {
                        !f.summary.is_all_zero_unread()
                            && f.handled_at_ms >= self.last_local_notifications_activity_ms
                    });
                if !unread_arrived_since_dispatch {
                    self.last_local_notifications_activity_ms = now_ms;
                }
            }
        }
    }

    pub fn classify_notification_push(
        &mut self,
        data: &Value,
        now_ms: i64,
    ) -> NotificationPushAction {
        self.classify_notification_push_for_channel("/notification/_", data, now_ms)
    }

    pub fn classify_notification_push_for_channel(
        &mut self,
        channel: &str,
        data: &Value,
        now_ms: i64,
    ) -> NotificationPushAction {
        let norm_channel = channel.trim();
        let Some(summary) = parse_notification_push_summary(data) else {
            // Unknown or malformed payload: Fail-Open outside the 6,000ms duplicate debounce window;
            // suppress consecutive identical unknown frames within 6,000ms to prevent ping-pong loops.
            if let Some(prev_unk) = self.last_unknown_notification_frame.as_ref() {
                if prev_unk.channel == norm_channel
                    && prev_unk.payload == *data
                    && now_ms >= prev_unk.handled_at_ms
                    && now_ms.saturating_sub(prev_unk.handled_at_ms)
                        < MESSAGE_BUS_NOTIFICATION_ECHO_WINDOW_MS
                {
                    return NotificationPushAction::SuppressSelfEcho;
                }
            }
            self.last_notification_frame = None;
            self.last_unknown_notification_frame = Some(ObservedUnknownNotificationFrame {
                channel: norm_channel.to_string(),
                payload: data.clone(),
                handled_at_ms: now_ms,
            });
            return NotificationPushAction::Actionable;
        };

        self.last_unknown_notification_frame = None;

        let within_local_fetch_or_mark = self.local_notifications_in_flight > 0
            || (self.last_local_notifications_activity_ms > 0
                && now_ms >= self.last_local_notifications_activity_ms
                && now_ms.saturating_sub(self.last_local_notifications_activity_ms)
                    <= MESSAGE_BUS_NOTIFICATION_ECHO_WINDOW_MS);

        let within_local_mark_read = self.local_mark_read_in_flight > 0
            || (self.last_local_mark_read_ms > 0
                && now_ms >= self.last_local_mark_read_ms
                && now_ms.saturating_sub(self.last_local_mark_read_ms)
                    <= MESSAGE_BUS_NOTIFICATION_ECHO_WINDOW_MS);

        let prev_same_channel = self
            .last_notification_frame
            .as_ref()
            .filter(|f| f.channel == norm_channel);

        // Rule B (pure duplicate frame): full semantic fingerprint (all unread counts +
        // `last_notification_id` + `recent` summary) is identical to the previous handled
        // `/notification/{uid}` frame within 6,000ms (or within 6,000ms of local notification fetch).
        if let Some(prev) = prev_same_channel {
            let within_prev_frame_6s = now_ms >= prev.handled_at_ms
                && now_ms.saturating_sub(prev.handled_at_ms)
                    <= MESSAGE_BUS_NOTIFICATION_ECHO_WINDOW_MS;
            if prev.summary == summary && (within_prev_frame_6s || within_local_fetch_or_mark) {
                return NotificationPushAction::SuppressSelfEcho;
            }
        }

        // Rule A (zero-unread self-echo): all unread counts == 0, no new unseen
        // `last_notification_id` or unread `recent` item, AND (within 6,000ms of local
        // `fetch_notifications_page` / `mark_notifications_read` OR matching previously observed
        // zero-unread fingerprint).
        if summary.is_all_zero_unread() {
            let has_new_unseen_id_or_recent = match prev_same_channel {
                Some(prev) => summary.has_new_id_or_recent_since(&prev.summary),
                None => false,
            };
            let prev_was_nonzero_unread =
                prev_same_channel.is_some_and(|prev| !prev.summary.is_all_zero_unread());
            let matches_prev_zero_fingerprint = prev_same_channel
                .is_some_and(|prev| prev.summary.is_all_zero_unread() && prev.summary == summary);
            let eligible_local_echo = if prev_was_nonzero_unread {
                within_local_mark_read
            } else {
                within_local_fetch_or_mark
            };
            if !has_new_unseen_id_or_recent
                && (eligible_local_echo || matches_prev_zero_fingerprint)
            {
                if prev_same_channel.map(|p| &p.summary) != Some(&summary) {
                    self.last_notification_frame = Some(ObservedNotificationFrame {
                        channel: norm_channel.to_string(),
                        summary,
                        handled_at_ms: now_ms,
                    });
                }
                return NotificationPushAction::SuppressSelfEcho;
            }
        }

        // Otherwise `Actionable` (any unread count delta including `1 -> 0` read-elsewhere,
        // new `last_notification_id` / `recent` head change, or first unseen state).
        if !summary.is_all_zero_unread() {
            if self.local_notifications_in_flight == 0 {
                self.last_local_notifications_activity_ms = 0;
            }
            if self.local_mark_read_in_flight == 0 {
                self.last_local_mark_read_ms = 0;
            }
        }
        self.last_notification_frame = Some(ObservedNotificationFrame {
            channel: norm_channel.to_string(),
            summary,
            handled_at_ms: now_ms,
        });
        NotificationPushAction::Actionable
    }

    /// Annotates a MessageBus batch in-place: attaches `"lindoSuppressedEcho": true` on any
    /// `/notification/{uid}` message classified as `SuppressSelfEcho` while preserving the full
    /// message object & `message_id` so client cursors always advance without stalling.
    pub fn annotate_poll_messages(&mut self, messages: &mut [Value], now_ms: i64) {
        for msg in messages.iter_mut() {
            let Some(obj) = msg.as_object_mut() else {
                continue;
            };
            let Some(channel) = obj
                .get("channel")
                .and_then(Value::as_str)
                .filter(|ch| {
                    ch.starts_with("/notification/") && ch.len() > "/notification/".len()
                })
                .map(str::to_string)
            else {
                continue;
            };
            let data = obj.get("data").cloned().unwrap_or(Value::Null);
            match self.classify_notification_push_for_channel(&channel, &data, now_ms) {
                NotificationPushAction::SuppressSelfEcho => {
                    obj.insert("lindoSuppressedEcho".to_string(), Value::Bool(true));
                }
                NotificationPushAction::Actionable => {
                    obj.remove("lindoSuppressedEcho");
                }
            }
        }
    }

    pub fn fallback_polling_needed(&self) -> bool {
        !self.live_confirmed
            || self.endpoint_unsupported
            || self.challenge_suspended
            || self.transport_suspended
            || self.auth_suspended
            || self.consecutive_challenges > 0
            || self.consecutive_transport_errors >= 2
    }

    pub fn status_json(&self, owner: &str, now_ms: i64) -> Value {
        let decision = self.can_poll_now(owner, now_ms);
        let (enabled, disabled_reason, backoff_remain_ms) = match decision {
            MessageBusDispatchDecision::Allowed { .. } => (true, "", 0),
            MessageBusDispatchDecision::Backoff { wait_ms, reason } => (false, reason, wait_ms),
            MessageBusDispatchDecision::Disabled { reason } => (false, reason, 0),
        };
        json!({
            "discovered": self.endpoint.is_some(),
            "baseUrl": self.endpoint.as_ref().map(|e| e.base_url.as_str()).unwrap_or(""),
            "crossOrigin": self.endpoint.as_ref().map(|e| e.cross_origin).unwrap_or(false),
            "hasSharedKey": self.shared_session_key.as_ref().is_some_and(|k| !k.is_empty()),
            "enabled": enabled,
            "liveConfirmed": self.live_confirmed,
            "fallbackPollingNeeded": self.fallback_polling_needed(),
            "endpointUnsupported": self.endpoint_unsupported,
            "challengeSuspended": self.challenge_suspended,
            "transportSuspended": self.transport_suspended,
            "authSuspended": self.auth_suspended,
            "disabledReason": disabled_reason,
            "backoffRemainingMs": backoff_remain_ms,
            "consecutiveChallenges": self.consecutive_challenges,
            "consecutiveTransportErrors": self.consecutive_transport_errors,
        })
    }
}
