// @contract
// Owned state:    BridgeEngine MessageBus isolated long-poll lane & dynamic Discourse HTML config discovery
// Inputs/Events:  poll_message_bus_isolated, message_bus_status_json, apply_dom_message_bus_config, cancel_active_message_bus_poll
// Forbidden:      holding nav_lock across 25s long-poll waits, consuming bg_sem/fg_sem, touching cf_authority/api_pacer/verify_coord/stickyIp
// Log tag:        [bridge.message_bus]
// Targeted test:  cargo test --manifest-path crates/lindo-core/Cargo.toml --locked --test message_bus_bdd

use super::*;
use crate::net::message_bus_policy::{
    is_allowed_message_bus_poll_url, parse_message_bus_response_body, MessageBusDispatchDecision,
    MessageBusPollOutcome,
};

/// Extracts Discourse's live `long_polling_base_url` and `<meta name="shared_session_key">`
/// from an already-loaded `https://linux.do` HTML document (0 extra network requests).
pub(super) const EXTRACT_MESSAGE_BUS_CONFIG_JS: &str = r#"(() => {
    try {
        if (location.origin !== 'https://linux.do') return null;
        let baseUrl = null;
        const setup = document.getElementById('data-discourse-setup') || document.querySelector('[data-discourse-setup]');
        if (setup) {
            baseUrl = setup.getAttribute('data-long-polling-base-url') || setup.getAttribute('data-message-bus-base-url') || null;
        }
        if (!baseUrl) {
            const pre = document.getElementById('data-preloaded');
            const raw = pre && (pre.getAttribute('data-preloaded') || pre.textContent);
            if (raw && raw.indexOf('long_polling_base_url') !== -1) {
                try {
                    const outer = JSON.parse(raw);
                    const ssRaw = outer && outer.siteSettings;
                    const ss = typeof ssRaw === 'string' ? JSON.parse(ssRaw) : ssRaw;
                    if (ss && typeof ss.long_polling_base_url === 'string') {
                        baseUrl = ss.long_polling_base_url;
                    }
                } catch (_) {}
            }
        }
        const skMeta = document.querySelector('meta[name="shared_session_key"]');
        const sharedKey = skMeta ? (skMeta.getAttribute('content') || '').trim() : '';
        const tsEl = document.querySelector('[data-sitekey]');
        const turnstileSitekey = tsEl ? (tsEl.getAttribute('data-sitekey') || '').trim() : '';
        if (!baseUrl && !sharedKey && !turnstileSitekey) return null;
        return {
            baseUrl: baseUrl ? String(baseUrl).trim() : null,
            sharedSessionKey: sharedKey || null,
            turnstileSitekey: turnstileSitekey || null
        };
    } catch (_) {
        return null;
    }
})()"#;

const MESSAGE_BUS_LONG_POLL_JS_TEMPLATE: &str = r#"(() => new Promise((resolve) => {
    const c = __LINDO_MB_CFG__;
    const timeoutMs = Math.max(4000, Number(c.timeoutMs) || 28000);
    const reqKey = String(c.reqKey || '');
    let settled = false;
    window.__lindoCoreActiveHttp = window.__lindoCoreActiveHttp || Object.create(null);
    window.__lindoCoreCancelledHttp = window.__lindoCoreCancelledHttp || Object.create(null);
    window.__lindoCoreCancelledKeys = window.__lindoCoreCancelledKeys || [];
    if (!window.__lindoCoreCancelHttp) {
        window.__lindoCoreCancelHttp = function(k) {
            try {
                if (typeof k === 'string' && k.length > 0) {
                    if (!window.__lindoCoreCancelledHttp[k]) {
                        window.__lindoCoreCancelledHttp[k] = 1;
                        window.__lindoCoreCancelledKeys.push(k);
                        while (window.__lindoCoreCancelledKeys.length > 128) {
                            const oldK = window.__lindoCoreCancelledKeys.shift();
                            if (oldK) delete window.__lindoCoreCancelledHttp[oldK];
                        }
                    }
                    const ac = window.__lindoCoreActiveHttp && window.__lindoCoreActiveHttp[k];
                    if (ac) { delete window.__lindoCoreActiveHttp[k]; ac.abort(); }
                }
            } catch (_) {}
        };
    }
    const isCancelledNow = () => Boolean(reqKey && window.__lindoCoreCancelledHttp && window.__lindoCoreCancelledHttp[reqKey]);
    const ctrl = new AbortController();
    let timedOut = false;
    const timer = setTimeout(() => {
        timedOut = true;
        try { ctrl.abort(); } catch (_) {}
    }, timeoutMs);
    const finish = (payload) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        try { if (reqKey && window.__lindoCoreActiveHttp) delete window.__lindoCoreActiveHttp[reqKey]; } catch (_) {}
        try { if (reqKey && window.__lindoCoreCancelledHttp) delete window.__lindoCoreCancelledHttp[reqKey]; } catch (_) {}
        resolve(payload);
    };
    (async () => {
        try {
            if (location.origin !== 'https://linux.do') {
                return finish({ originLost: true });
            }
            if (isCancelledNow()) {
                return finish({ aborted: true });
            }
            const headers = Object.assign({}, c.headers || {});
            if (!c.crossOrigin) {
                const token = window.__lindoCsrf || (!window.__lindoIgnoreDomCsrf && document.querySelector('meta[name="csrf-token"]')?.content) || '';
                if (token) headers['X-CSRF-Token'] = token;
            }
            if (reqKey) window.__lindoCoreActiveHttp[reqKey] = ctrl;
            const r = await fetch(c.url, {
                method: 'POST',
                headers,
                credentials: c.crossOrigin ? 'omit' : 'include',
                cache: 'no-store',
                body: new URLSearchParams(c.form || []),
                signal: ctrl.signal
            });
            const body = await r.text();
            return finish({
                status: r.status,
                body,
                challenge: r.headers.get('cf-mitigated') || '',
                retryAfter: r.headers.get('Retry-After') || '',
                contentType: r.headers.get('content-type') || ''
            });
        } catch (err) {
            return finish({
                aborted: isCancelledNow() || (!timedOut && err && err.name === 'AbortError'),
                timedOut,
                netErr: String((err && err.message) || err || 'Network error')
            });
        }
    })();
}))()"#;

const MESSAGE_BUS_DISCOVERY_FETCH_JS: &str = r#"(() => new Promise((resolve) => {
    const ctrl = new AbortController();
    const timer = setTimeout(() => { try { ctrl.abort(); } catch (_) {} }, 8000);
    (async () => {
        try {
            if (location.origin !== 'https://linux.do') return resolve({ status: 0, html: '' });
            const r = await fetch('https://linux.do/about', {
                method: 'GET',
                credentials: 'include',
                cache: 'no-store',
                headers: {
                    'Accept': 'text/html,application/xhtml+xml',
                    'Discourse-Background': 'true'
                },
                signal: ctrl.signal
            });
            const cf = r.headers.get('cf-mitigated') || '';
            const ct = r.headers.get('content-type') || '';
            let html = '';
            if (r.ok && !cf) {
                html = await r.text();
            } else if (r.status === 403 || r.status === 429 || r.status === 503) {
                html = (await r.text()).slice(0, 16384);
            }
            resolve({ status: r.status, challenge: cf, contentType: ct, html });
        } catch (_) {
            resolve({ status: 0, challenge: '', contentType: '', html: '' });
        } finally {
            clearTimeout(timer);
        }
    })();
}))()"#;

fn extract_html_attr(tag: &str, attr_name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle_dq = format!("{attr_name}=\"");
    if let Some(idx) = lower.find(&needle_dq) {
        let start = idx + needle_dq.len();
        if let Some(end) = tag[start..].find('"') {
            let val = tag[start..start + end].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    let needle_sq = format!("{attr_name}='");
    if let Some(idx) = lower.find(&needle_sq) {
        let start = idx + needle_sq.len();
        if let Some(end) = tag[start..].find('\'') {
            let val = tag[start..start + end].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

/// Parses Discourse's `<meta name="shared_session_key" content="...">` and
/// `long_polling_base_url` (from `#data-discourse-setup` or `#data-preloaded` JSON)
/// from raw Discourse HTML without executing scripts or navigating the WebView.
pub(crate) fn parse_message_bus_config_from_html(html: &str) -> (Option<String>, Option<String>) {
    let mut base_url: Option<String> = None;
    let mut shared_key: Option<String> = None;
    let lower = html.to_ascii_lowercase();

    // 1. `<meta name="shared_session_key" content="...">`
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find("<meta") {
        let start = search_from + rel;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let tag = &html[start..=start + end_rel];
        let tag_lower = &lower[start..=start + end_rel];
        if shared_key.is_none()
            && (tag_lower.contains("name=\"shared_session_key\"")
                || tag_lower.contains("name='shared_session_key'"))
        {
            shared_key = extract_html_attr(tag, "content");
        }
        if base_url.is_none()
            && (tag_lower.contains("data-long-polling-base-url")
                || tag_lower.contains("data-message-bus-base-url"))
        {
            base_url = extract_html_attr(tag, "data-long-polling-base-url")
                .or_else(|| extract_html_attr(tag, "data-message-bus-base-url"));
        }
        search_from = start + end_rel + 1;
        if shared_key.is_some() && base_url.is_some() {
            break;
        }
    }

    // 2. Fallback: look for `"long_polling_base_url":"..."` inside `#data-preloaded` JSON
    if base_url.is_none() {
        for marker in ["\"long_polling_base_url\":\"", "&quot;long_polling_base_url&quot;:&quot;"] {
            if let Some(pos) = html.find(marker) {
                let val_start = pos + marker.len();
                let close = if marker.starts_with('&') { "&quot;" } else { "\"" };
                if let Some(val_end) = html[val_start..].find(close) {
                    let raw = html[val_start..val_start + val_end]
                        .replace("\\/", "/")
                        .trim()
                        .to_string();
                    if !raw.is_empty() {
                        base_url = Some(raw);
                        break;
                    }
                }
            }
        }
    }

    // Discourse default when `long_polling_base_url` is unset on a valid Discourse HTML doc is "/".
    if base_url.is_none()
        && (lower.contains("data-discourse-setup") || lower.contains("id=\"data-preloaded\""))
    {
        base_url = Some("/".to_string());
    }

    (base_url, shared_key)
}

pub(crate) fn is_valid_turnstile_sitekey(raw: &str) -> bool {
    let trimmed = raw.trim();
    (8..=80).contains(&trimmed.len())
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Extracts Cloudflare Turnstile Pre-Clearance `data-sitekey="..."` from live Discourse HTML
/// so on-demand silent reading-sync renewal can mint a fresh `cf_clearance` for the current IP
/// without navigating away from `/__lindo_bridge__` or stripping CookieStore entries.
pub(crate) fn extract_turnstile_sitekey_from_html(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    for needle in ["data-sitekey=\"", "data-sitekey='"] {
        let quote = if needle.ends_with('\'') { '\'' } else { '"' };
        let mut cursor = 0usize;
        while let Some(rel) = lower[cursor..].find(needle) {
            let start = cursor + rel + needle.len();
            if let Some(end_rel) = html[start..].find(quote) {
                let candidate = html[start..start + end_rel].trim();
                if is_valid_turnstile_sitekey(candidate) {
                    return Some(candidate.to_string());
                }
                cursor = start + end_rel + 1;
            } else {
                break;
            }
        }
    }
    None
}

fn parse_retry_after_ms(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed
        .parse::<u64>()
        .ok()
        .map(|secs| (secs.saturating_mul(1_000)).min(600_000) as i64)
}

impl BridgeEngine {
    pub(super) fn current_message_bus_owner(&self) -> String {
        let st = self.state.lock().unwrap();
        st.current_user
            .as_ref()
            .map(|u| u.username.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_default()
    }

    pub(super) fn apply_dom_message_bus_config(&self, dom_cfg: &Value) {
        let Some(obj) = dom_cfg.as_object() else {
            return;
        };
        let base_url = obj.get("baseUrl").and_then(Value::as_str);
        let shared_key = obj.get("sharedSessionKey").and_then(Value::as_str);
        let sitekey = obj
            .get("turnstileSitekey")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| is_valid_turnstile_sitekey(s));
        let owner = self.current_message_bus_owner();
        let now_ms = now_epoch_ms() as i64;
        let mut rt = self.inner.lock().unwrap();
        if let Some(sk) = sitekey {
            rt.turnstile_sitekey = Some(sk.to_string());
        }
        if base_url.is_none() && shared_key.is_none() {
            return;
        }
        let effective_base = base_url.or_else(|| {
            if shared_key.is_some() {
                None
            } else {
                Some("/")
            }
        });
        rt.message_bus
            .apply_discovered_config(effective_base, shared_key, &owner, now_ms);
    }

    /// Aborts any in-flight 25s MessageBus long-poll immediately so `nav_lock.write()`,
    /// route recycle, verify modals, or account switches never wait on long-polling.
    pub(super) fn cancel_active_message_bus_poll(&self) {
        let active_key = self.inner.lock().unwrap().active_message_bus_req_key.take();
        if let Some(req_key) = active_key {
            let cancel_js = format!(
                "(() => {{ try {{ if (window.__lindoCoreCancelHttp) window.__lindoCoreCancelHttp({}); }} catch (_) {{}} return true; }})()",
                json!(req_key)
            );
            spawn_async(async move {
                let _ = native_call("evaluate", json!({ "script": cancel_js }), 2).await;
            });
        }
    }

    pub fn message_bus_status_json(&self) -> Value {
        let owner = self.current_message_bus_owner();
        let now_ms = now_epoch_ms() as i64;
        self.inner.lock().unwrap().message_bus.status_json(&owner, now_ms)
    }

    async fn maybe_discover_message_bus_config(
        &self,
        owner: &str,
        session_gen_at_start: u64,
        now_ms: i64,
    ) {
        if owner.is_empty() || self.session_generation.load(Ordering::Acquire) != session_gen_at_start {
            return;
        }
        let should_discover = {
            let active_fg = self.active_fg_requests.load(Ordering::Acquire);
            let now = Instant::now();
            let mut rt = self.inner.lock().unwrap();
            if rt.verifying
                || rt.login_window_open
                || rt.silent_reading_sync_active
                || !rt.initialized
                || !rt.origin_ready
                || rt.bootstrap_challenged
                || rt.bridge_evicted_idle
                || rt.background_backoff(now).is_some()
                || rt.message_bus_post_verify_grace_ms(now, active_fg).is_some()
                || !rt.message_bus.can_attempt_discovery(now_ms)
            {
                false
            } else {
                rt.message_bus.mark_discovery_attempted(now_ms);
                true
            }
        };
        if !should_discover {
            return;
        }
        let Ok(res) = native_call(
            "evaluate",
            json!({ "script": MESSAGE_BUS_DISCOVERY_FETCH_JS }),
            10,
        )
        .await
        else {
            let mut rt = self.inner.lock().unwrap();
            if self.session_generation.load(Ordering::Acquire) == session_gen_at_start {
                rt.message_bus
                    .note_discovery_incomplete(false, now_epoch_ms() as i64);
            }
            return;
        };
        // Reject stale discovery results if session/account changed during the async HTML fetch.
        if self.session_generation.load(Ordering::Acquire) != session_gen_at_start
            || self.current_message_bus_owner() != owner
        {
            return;
        }
        let status = res.get("status").and_then(Value::as_u64).unwrap_or(0);
        let challenge = res
            .get("challenge")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let content_type = res
            .get("contentType")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let html = res.get("html").and_then(Value::as_str).unwrap_or_default();
        let challenged = !challenge.is_empty()
            || status == 429
            || crate::net::challenge_classify::is_bridge_cloudflare_challenge(
                status as i32,
                html,
                challenge,
            )
            || (content_type.to_ascii_lowercase().contains("text/html")
                && status >= 400
                && crate::net::challenge_classify::looks_like_cloudflare_challenge(html));
        if status != 200 || challenged || html.is_empty() {
            let mut rt = self.inner.lock().unwrap();
            if self.session_generation.load(Ordering::Acquire) == session_gen_at_start {
                rt.message_bus
                    .note_discovery_incomplete(challenged, now_epoch_ms() as i64);
            }
            return;
        }
        let (base_url, shared_key) = parse_message_bus_config_from_html(html);
        let discovered_sitekey = extract_turnstile_sitekey_from_html(html);
        let mut rt = self.inner.lock().unwrap();
        if self.session_generation.load(Ordering::Acquire) != session_gen_at_start {
            return;
        }
        if let Some(sk) = discovered_sitekey {
            rt.turnstile_sitekey = Some(sk);
        }
        if base_url.is_some() || shared_key.is_some() {
            rt.message_bus.apply_discovered_config(
                base_url.as_deref(),
                shared_key.as_deref(),
                owner,
                now_epoch_ms() as i64,
            );
        } else {
            rt.message_bus
                .note_discovery_incomplete(false, now_epoch_ms() as i64);
        }
    }

    /// Executes one strictly isolated, single-flight Discourse MessageBus long-poll cycle.
    ///
    /// Risk guardrails:
    /// - Dedicated `message_bus_sem` (1 permit): never starves `priority_gate` or media lanes.
    /// - Never holds `nav_lock` across the 25s long-poll wait; aborts immediately on recycle/verify/logout.
    /// - Never mutates `cf_authority`, `api_pacer`, `verify_coord`, or `stickyIp`.
    /// - Immediately disables on non-challenge 404/405/410 and suspends after 3 CF challenges.
    pub(super) async fn poll_message_bus_isolated(
        &self,
        app: &CoreHostHandle,
        params: Value,
    ) -> Result<Value, String> {
        let client_id = params
            .get("clientId")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if client_id.is_empty() {
            return Err("缺少 MessageBus clientId".to_string());
        }
        let mut channels_form: Vec<(String, String)> = Vec::new();
        if let Some(obj) = params.get("channels").and_then(Value::as_object) {
            for (ch, cursor) in obj {
                let val = match cursor {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => continue,
                };
                channels_form.push((ch.clone(), val));
            }
        }
        if channels_form.is_empty() {
            let status = self.message_bus_status_json();
            return Ok(json!({
                "messages": [],
                "deferred": true,
                "nextDelayMs": 10_000,
                "liveConfirmed": status["liveConfirmed"],
                "fallbackPollingNeeded": status["fallbackPollingNeeded"],
                "unsupported": status["endpointUnsupported"],
                "suspended": status["challengeSuspended"].as_bool().unwrap_or(false)
                    || status["transportSuspended"].as_bool().unwrap_or(false)
                    || status["authSuspended"].as_bool().unwrap_or(false),
                "disabledReason": "no_channels",
            }));
        }

        let session_gen_at_start = self.session_generation.load(Ordering::Acquire);
        let owner = self.current_message_bus_owner();
        let is_foreground = params
            .get("foreground")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let disable_long_polling = params
            .get("disableLongPolling")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        // Single-flight gate: if another long-poll is already active, yield immediately without queueing.
        let Ok(_mb_permit) = self.message_bus_sem.try_acquire() else {
            let status = self.message_bus_status_json();
            return Ok(json!({
                "messages": [],
                "deferred": true,
                "nextDelayMs": 3_000,
                "liveConfirmed": status["liveConfirmed"],
                "fallbackPollingNeeded": status["fallbackPollingNeeded"],
                "unsupported": status["endpointUnsupported"],
                "suspended": false,
                "disabledReason": "in_flight",
            }));
        };

        // Pre-dispatch bridge health & anti-storm gate (never wake evicted bridge or collide with verify/429).
        {
            let now = Instant::now();
            let active_fg = self.active_fg_requests.load(Ordering::Acquire);
            let rt = self.inner.lock().unwrap();
            let defer_reason: Option<(&str, i64)> = if owner.is_empty() {
                Some(("logged_out", 12_000))
            } else if rt.verifying || rt.login_window_open || rt.silent_reading_sync_active {
                Some(("verifying", 8_000))
            } else if !rt.initialized || !rt.origin_ready || rt.bootstrap_challenged || rt.bridge_evicted_idle {
                Some(("bridge_not_ready", 12_000))
            } else if let Some(wait_resp) = rt.background_backoff(now) {
                let wait = wait_resp.rate_limited_ms.unwrap_or(15_000).clamp(5_000, 180_000) as i64;
                Some(("global_backoff", wait))
            } else if let Some(grace_ms) = rt.message_bus_post_verify_grace_ms(now, active_fg) {
                Some(("post_verify_quiet", grace_ms))
            } else {
                None
            };
            if let Some((reason, wait_ms)) = defer_reason {
                let status = rt.message_bus.status_json(&owner, now_epoch_ms() as i64);
                return Ok(json!({
                    "messages": [],
                    "deferred": true,
                    "nextDelayMs": wait_ms,
                    "liveConfirmed": status["liveConfirmed"],
                    "fallbackPollingNeeded": status["fallbackPollingNeeded"],
                    "unsupported": status["endpointUnsupported"],
                    // Never permanently suspend on transient cold-start/account-switch `logged_out`.
                    "suspended": false,
                    "disabledReason": reason,
                }));
            }
        }

        // Zero-surprise lazy discovery if no real Discourse HTML document has been loaded yet,
        // or if a cross-origin `shared_session_key` needs refresh after AuthRejected.
        let now_ms = now_epoch_ms() as i64;
        self.maybe_discover_message_bus_config(&owner, session_gen_at_start, now_ms)
            .await;

        // Re-verify session generation & active owner after discovery await before dispatching poll.
        if self.session_generation.load(Ordering::Acquire) != session_gen_at_start
            || self.current_message_bus_owner() != owner
            || owner.is_empty()
        {
            return Ok(json!({
                "messages": [],
                "deferred": true,
                "nextDelayMs": 5_000,
                "liveConfirmed": false,
                "fallbackPollingNeeded": true,
                "unsupported": false,
                "suspended": false,
                "disabledReason": "session_changed",
            }));
        }

        let dispatch = self
            .inner
            .lock()
            .unwrap()
            .message_bus
            .can_poll_now(&owner, now_epoch_ms() as i64);
        let (base_url, cross_origin, shared_session_key) = match dispatch {
            MessageBusDispatchDecision::Allowed {
                base_url,
                cross_origin,
                shared_session_key,
            } => (base_url, cross_origin, shared_session_key),
            MessageBusDispatchDecision::Backoff { wait_ms, reason } => {
                let status = self.message_bus_status_json();
                return Ok(json!({
                    "messages": [],
                    "deferred": true,
                    "nextDelayMs": wait_ms,
                    "liveConfirmed": status["liveConfirmed"],
                    "fallbackPollingNeeded": true,
                    "unsupported": status["endpointUnsupported"],
                    "suspended": false,
                    "disabledReason": reason,
                }));
            }
            MessageBusDispatchDecision::Disabled { reason } => {
                let status = self.message_bus_status_json();
                let is_transient = matches!(reason, "logged_out" | "undiscovered" | "missing_shared_session_key");
                return Ok(json!({
                    "messages": [],
                    "deferred": is_transient,
                    "nextDelayMs": if is_transient { 12_000 } else { 0 },
                    "liveConfirmed": false,
                    "fallbackPollingNeeded": true,
                    "unsupported": status["endpointUnsupported"],
                    "suspended": !is_transient,
                    "disabledReason": reason,
                }));
            }
        };

        let encoded_id = percent_encode_component(client_id);
        let poll_url = if disable_long_polling {
            format!("{base_url}/message-bus/{encoded_id}/poll?dlp=t")
        } else {
            format!("{base_url}/message-bus/{encoded_id}/poll")
        };
        if !is_allowed_message_bus_poll_url(&poll_url) {
            return Err("Blocked non-allowlisted MessageBus URL".to_string());
        }

        // Strict official Discourse CORS header set for cross-origin MessageBus:
        // Access-Control-Allow-Headers: X-SILENCE-LOGGER, X-Shared-Session-Key, Dont-Chunk, Discourse-Present
        let mut headers = serde_json::Map::new();
        headers.insert("X-SILENCE-LOGGER".to_string(), json!("true"));
        headers.insert("Dont-Chunk".to_string(), json!("true"));
        if is_foreground {
            headers.insert("Discourse-Present".to_string(), json!("true"));
        }
        if cross_origin {
            if let Some(key) = shared_session_key {
                headers.insert("X-Shared-Session-Key".to_string(), json!(key));
            }
        } else {
            headers.insert("X-Requested-With".to_string(), json!("XMLHttpRequest"));
        }

        let seq = self.message_bus_req_seq.fetch_add(1, Ordering::Relaxed);
        let req_key = format!("mb_{}_{}", now_epoch_ms(), seq);
        {
            let mut rt = self.inner.lock().unwrap();
            rt.active_message_bus_req_key = Some(req_key.clone());
        }
        struct ActivePollKeyGuard<'a> {
            inner: &'a StdMutex<BridgeRuntime>,
            req_key: String,
            disarmed: bool,
        }
        impl ActivePollKeyGuard<'_> {
            fn disarm(&mut self) {
                self.disarmed = true;
                let mut rt = self.inner.lock().unwrap();
                if rt.active_message_bus_req_key.as_deref() == Some(self.req_key.as_str()) {
                    rt.active_message_bus_req_key = None;
                }
            }
        }
        impl Drop for ActivePollKeyGuard<'_> {
            fn drop(&mut self) {
                let should_abort_in_webview = {
                    let mut rt = self.inner.lock().unwrap();
                    let was_active =
                        rt.active_message_bus_req_key.as_deref() == Some(self.req_key.as_str());
                    if was_active {
                        rt.active_message_bus_req_key = None;
                    }
                    !self.disarmed && was_active
                };
                // If this async task was aborted externally (e.g. `lindo_core_cancel` on background/switch),
                // proactively abort the in-flight 28s `fetch()` inside the WebView outside the lock.
                if should_abort_in_webview {
                    let cancel_js = format!(
                        "(() => {{ try {{ if (window.__lindoCoreCancelHttp) window.__lindoCoreCancelHttp({}); }} catch (_) {{}} return true; }})()",
                        json!(self.req_key)
                    );
                    spawn_async(async move {
                        let _ = native_call("evaluate", json!({ "script": cancel_js }), 2).await;
                    });
                }
            }
        }
        let mut active_key_guard = ActivePollKeyGuard {
            inner: &self.inner,
            req_key: req_key.clone(),
            disarmed: false,
        };

        let timeout_ms: u64 = if disable_long_polling { 12_000 } else { 28_000 };
        let ipc_timeout_secs: u64 = if disable_long_polling { 16 } else { 32 };
        let cfg = json!({
            "url": poll_url,
            "crossOrigin": cross_origin,
            "headers": headers,
            "form": channels_form,
            "timeoutMs": timeout_ms,
            "reqKey": req_key,
        });
        let script = MESSAGE_BUS_LONG_POLL_JS_TEMPLATE.replace(
            "__LINDO_MB_CFG__",
            &serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".to_string()),
        );

        let eval_res = native_call("evaluate", json!({ "script": script }), ipc_timeout_secs).await;
        active_key_guard.disarm();

        // If session switched while long-poll was open, discard silently without mutating new account state.
        if self.session_generation.load(Ordering::Acquire) != session_gen_at_start {
            return Ok(json!({
                "messages": [],
                "deferred": true,
                "nextDelayMs": 5_000,
                "liveConfirmed": false,
                "fallbackPollingNeeded": true,
                "unsupported": false,
                "suspended": false,
                "disabledReason": "session_changed",
            }));
        }

        let now_after = now_epoch_ms() as i64;
        match eval_res {
            Ok(v) if v.is_object() => {
                if v.get("aborted").and_then(Value::as_bool) == Some(true)
                    || v.get("originLost").and_then(Value::as_bool) == Some(true)
                {
                    let step = self
                        .inner
                        .lock()
                        .unwrap()
                        .message_bus
                        .record_poll_outcome(MessageBusPollOutcome::LocalDefer { wait_ms: 4_000 }, now_after);
                    let status = self.message_bus_status_json();
                    return Ok(json!({
                        "messages": [],
                        "deferred": true,
                        "nextDelayMs": step.next_delay_ms,
                        "liveConfirmed": status["liveConfirmed"],
                        "fallbackPollingNeeded": status["fallbackPollingNeeded"],
                        "unsupported": false,
                        "suspended": false,
                        "disabledReason": "aborted_by_lifecycle",
                    }));
                }

                let status_code = v.get("status").and_then(Value::as_u64).unwrap_or(0) as u16;
                let body = v.get("body").and_then(Value::as_str).unwrap_or_default();
                let challenge_hdr = v.get("challenge").and_then(Value::as_str).unwrap_or_default();
                let content_type = v.get("contentType").and_then(Value::as_str).unwrap_or_default();
                let retry_after = v.get("retryAfter").and_then(Value::as_str).unwrap_or_default();
                let is_cf = Self::is_cf_challenge_response(status_code, challenge_hdr, content_type, body);

                if status_code == 200 && !is_cf {
                    match parse_message_bus_response_body(body) {
                        Ok(mut messages) => {
                            let had_messages = messages
                                .iter()
                                .any(|m| m.get("channel").and_then(Value::as_str) != Some("/__status"));
                            let step = {
                                let mut rt = self.inner.lock().unwrap();
                                rt.message_bus
                                    .annotate_poll_messages(&mut messages, now_after);
                                rt.message_bus.record_poll_outcome(
                                    MessageBusPollOutcome::Success { had_messages },
                                    now_after,
                                )
                            };
                            return Ok(json!({
                                "messages": messages,
                                "deferred": false,
                                "nextDelayMs": step.next_delay_ms,
                                "liveConfirmed": true,
                                "fallbackPollingNeeded": false,
                                "unsupported": false,
                                "suspended": false,
                                "disabledReason": "",
                            }));
                        }
                        Err(_) => {
                            let step = self
                                .inner
                                .lock()
                                .unwrap()
                                .message_bus
                                .record_poll_outcome(MessageBusPollOutcome::TransportError, now_after);
                            return Ok(json!({
                                "messages": [],
                                "deferred": true,
                                "nextDelayMs": step.next_delay_ms,
                                "liveConfirmed": false,
                                "fallbackPollingNeeded": true,
                                "unsupported": false,
                                "suspended": step.suspended,
                                "disabledReason": "invalid_payload",
                            }));
                        }
                    }
                }

                if matches!(status_code, 404 | 405 | 410) && !is_cf {
                    let step = self
                        .inner
                        .lock()
                        .unwrap()
                        .message_bus
                        .record_poll_outcome(MessageBusPollOutcome::UnsupportedEndpoint, now_after);
                    emit_diag(
                        app,
                        "INFO",
                        "NET",
                        "MessageBus",
                        "站点当前路由未开启 MessageBus 长轮询，已自动退回低频轮询",
                        Some(&format!("status={status_code} crossOrigin={cross_origin}")),
                    );
                    return Ok(json!({
                        "messages": [],
                        "deferred": false,
                        "nextDelayMs": step.next_delay_ms,
                        "liveConfirmed": false,
                        "fallbackPollingNeeded": true,
                        "unsupported": true,
                        "suspended": true,
                        "disabledReason": "endpoint_unsupported",
                    }));
                }

                if is_cf || status_code == 429 {
                    let retry_ms = parse_retry_after_ms(retry_after);
                    let step = self.inner.lock().unwrap().message_bus.record_poll_outcome(
                        MessageBusPollOutcome::ChallengeOrRateLimit {
                            retry_after_ms: retry_ms,
                        },
                        now_after,
                    );
                    emit_diag(
                        app,
                        "WARN",
                        "NET",
                        "MessageBus",
                        if step.suspended {
                            "MessageBus 长轮询连续触发站点风控，已静默暂停并切回安全轮询（不影响看帖与过盾）"
                        } else {
                            "MessageBus 长轮询触发限流/质询，已静默退避（不影响正常浏览）"
                        },
                        Some(&format!(
                            "status={status_code} cf={is_cf} nextDelayMs={} suspended={}",
                            step.next_delay_ms, step.suspended
                        )),
                    );
                    return Ok(json!({
                        "messages": [],
                        "deferred": true,
                        "nextDelayMs": step.next_delay_ms,
                        "liveConfirmed": false,
                        "fallbackPollingNeeded": true,
                        "unsupported": false,
                        "suspended": step.suspended,
                        "disabledReason": if step.suspended { "challenge_suspended" } else { "challenge_backoff" },
                    }));
                }

                if status_code == 401 || (status_code == 403 && !is_cf) {
                    let step = self
                        .inner
                        .lock()
                        .unwrap()
                        .message_bus
                        .record_poll_outcome(MessageBusPollOutcome::AuthRejected, now_after);
                    return Ok(json!({
                        "messages": [],
                        "deferred": true,
                        "nextDelayMs": step.next_delay_ms,
                        "liveConfirmed": false,
                        "fallbackPollingNeeded": true,
                        "unsupported": false,
                        "suspended": step.suspended,
                        "disabledReason": "auth_rejected",
                    }));
                }

                // Pure timeout on long-poll (server held >28s with no response) is normal idle expiry, NOT an error!
                if status_code == 0 && v.get("timedOut").and_then(Value::as_bool) == Some(true) && !disable_long_polling {
                    let step = self
                        .inner
                        .lock()
                        .unwrap()
                        .message_bus
                        .record_poll_outcome(MessageBusPollOutcome::LocalDefer { wait_ms: 3_000 }, now_after);
                    let status = self.message_bus_status_json();
                    return Ok(json!({
                        "messages": [],
                        "deferred": false,
                        "nextDelayMs": step.next_delay_ms,
                        "liveConfirmed": status["liveConfirmed"],
                        "fallbackPollingNeeded": status["fallbackPollingNeeded"],
                        "unsupported": false,
                        "suspended": false,
                        "disabledReason": "",
                    }));
                }

                let step = self
                    .inner
                    .lock()
                    .unwrap()
                    .message_bus
                    .record_poll_outcome(MessageBusPollOutcome::TransportError, now_after);
                Ok(json!({
                    "messages": [],
                    "deferred": true,
                    "nextDelayMs": step.next_delay_ms,
                    "liveConfirmed": false,
                    "fallbackPollingNeeded": true,
                    "unsupported": false,
                    "suspended": step.suspended,
                    "disabledReason": if step.suspended { "transport_suspended" } else { "transport_backoff" },
                }))
            }
            _ => {
                let step = self
                    .inner
                    .lock()
                    .unwrap()
                    .message_bus
                    .record_poll_outcome(MessageBusPollOutcome::TransportError, now_after);
                Ok(json!({
                    "messages": [],
                    "deferred": true,
                    "nextDelayMs": step.next_delay_ms,
                    "liveConfirmed": false,
                    "fallbackPollingNeeded": true,
                    "unsupported": false,
                    "suspended": step.suspended,
                    "disabledReason": if step.suspended { "transport_suspended" } else { "ipc_error" },
                }))
            }
        }
    }
}
