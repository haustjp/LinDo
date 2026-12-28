// @contract
// Owned state:    BridgeRuntimeState & RescueBarTracker (shared Win32 WebView2 / Linux WebKitGTK bridge state)
// Inputs/Events:  mutated strictly by win_webview_bridge.rs and linux_webview_bridge.rs
// Forbidden:      duplicating static Atomic* mirror flags or rescue bar protocol per desktop OS backend
// Log tag:        [webview.runtime_state]
// Targeted test:  cargo test --manifest-path desktop-tauri/src-tauri/Cargo.toml --locked

#[cfg(any(target_os = "windows", target_os = "linux"))]
use crate::platform_bridge::DocumentChallenge;
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
#[cfg(any(target_os = "windows", target_os = "linux"))]
use std::sync::atomic::AtomicBool;

pub const RESCUE_TITLE_CMD_PREFIX: &str = "__lindo_rescue_switch__:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RescueBarSpec {
    pub nonce: String,
    pub target_mode: String,
    pub label: String,
    pub reason: String,
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub struct RescueBarTracker {
    seq: AtomicU64,
    active: OnceLock<Mutex<Option<RescueBarSpec>>>,
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
impl RescueBarTracker {
    pub const fn new() -> Self {
        Self {
            seq: AtomicU64::new(1),
            active: OnceLock::new(),
        }
    }

    fn slot(&self) -> &Mutex<Option<RescueBarSpec>> {
        self.active.get_or_init(|| Mutex::new(None))
    }

    pub fn set_rescue_bar(
        &self,
        visible: bool,
        target_mode_raw: Option<&str>,
        label_raw: Option<&str>,
        reason_raw: Option<&str>,
    ) -> Option<RescueBarSpec> {
        let normalized_mode = target_mode_raw
            .map(str::trim)
            .and_then(normalize_rescue_target_mode);
        let next = if visible {
            normalized_mode.map(|mode| {
                let id = self.seq.fetch_add(1, Ordering::Relaxed);
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0);
                let nonce = format!("rb_{id:x}_{ts:x}");
                let fallback_label = default_rescue_action_label(mode);
                let label = label_raw
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(fallback_label)
                    .to_string();
                let reason = reason_raw
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("widget_blocked")
                    .to_string();
                RescueBarSpec {
                    nonce,
                    target_mode: mode.to_string(),
                    label,
                    reason,
                }
            })
        } else {
            None
        };
        if let Ok(mut guard) = self.slot().lock() {
            *guard = next.clone();
        }
        next
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.slot().lock() {
            *guard = None;
        }
    }

    pub fn active(&self) -> Option<RescueBarSpec> {
        self.slot().lock().ok().and_then(|g| g.clone())
    }

    /// Atomically validates and consumes a single-use title-command click from the open verify WebView.
    pub fn consume_title_command(&self, title: &str) -> Option<String> {
        let candidate_nonce = title.trim().strip_prefix(RESCUE_TITLE_CMD_PREFIX)?.trim();
        if candidate_nonce.is_empty() {
            return None;
        }
        let mut guard = self.slot().lock().ok()?;
        let matches = guard
            .as_ref()
            .is_some_and(|spec| spec.nonce == candidate_nonce);
        if matches {
            guard.take().map(|spec| spec.target_mode)
        } else {
            None
        }
    }
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub fn normalize_rescue_target_mode(raw: &str) -> Option<&'static str> {
    if raw.eq_ignore_ascii_case("ech_force_direct") {
        Some("ech_force_direct")
    } else if raw.eq_ignore_ascii_case("smart_auto") {
        Some("smart_auto")
    } else if raw.eq_ignore_ascii_case("system_default") {
        Some("system_default")
    } else {
        None
    }
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub fn default_rescue_action_label(target_mode: &str) -> &'static str {
    match target_mode {
        "smart_auto" => "切换代理优先重试",
        "system_default" => "跟随系统网络重试",
        _ => "切换内置直连重试",
    }
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub fn format_rescue_window_title(visible: bool, login: bool) -> &'static str {
    if visible {
        if login {
            "登录 LINUX DO · 验证码加载受阻"
        } else {
            "安全确认 · 验证码加载受阻"
        }
    } else if login {
        "登录 LINUX DO"
    } else {
        "安全确认"
    }
}

/// Builds an isolated, closed-Shadow-DOM floating top rescue bar synchronization script for
/// Windows WebView2 and Linux WebKitGTK (`lindo_isolated` world).
/// - When `spec` is `None`: removes `#__lindo_site_rescue_host__` cleanly if present.
/// - When `spec` is `Some`: mounts or updates a compact top bar above `/challenge` or `/login`
///   whose button signals Rust via `document.title = "__lindo_rescue_switch__:<nonce>"`.
#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub fn build_rescue_bar_sync_js(spec: Option<&RescueBarSpec>) -> String {
    let Some(spec) = spec else {
        return r#"(() => {
  try {
    const el = document.getElementById("__lindo_site_rescue_host__");
    if (el && el.parentNode) el.parentNode.removeChild(el);
  } catch (_) {}
  return true;
})()"#
            .to_string();
    };

    let summary = if spec.reason == "challenge_loop" {
        "验证反复跳转，可切换网络通道重试"
    } else {
        "验证码加载受阻，可切换网络通道重试"
    };
    let nonce_json = json!(spec.nonce).to_string();
    let summary_json = json!(summary).to_string();
    let label_json = json!(spec.label).to_string();
    let cmd_prefix_json = json!(RESCUE_TITLE_CMD_PREFIX).to_string();

    format!(
        r#"(() => {{
  try {{
    const root = document.documentElement;
    if (!root) return false;
    const nonce = {nonce_json};
    const existing = document.getElementById("__lindo_site_rescue_host__");
    if (existing) {{
      if (existing.getAttribute("data-nonce") === nonce) return true;
      if (existing.parentNode) existing.parentNode.removeChild(existing);
    }}
    const host = document.createElement("div");
    host.id = "__lindo_site_rescue_host__";
    host.setAttribute("data-nonce", nonce);
    host.style.cssText = "all:initial !important; position:fixed !important; top:8px !important; left:10px !important; right:10px !important; z-index:2147483647 !important; pointer-events:none !important;";
    const shadow = host.attachShadow({{ mode: "closed" }});
    const style = document.createElement("style");
    style.textContent = `
      :host {{ all: initial; }}
      .bar {{
        pointer-events: auto;
        box-sizing: border-box;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        width: 100%;
        padding: 7px 8px 7px 12px;
        border-radius: 11px;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
        background: rgba(24, 27, 34, 0.96);
        color: #f3f4f6;
        border: 1px solid rgba(255, 255, 255, 0.14);
        box-shadow: 0 10px 28px rgba(0, 0, 0, 0.34);
      }}
      @media (prefers-color-scheme: light) {{
        .bar {{
          background: rgba(255, 255, 255, 0.97);
          color: #1f2329;
          border: 1px solid rgba(15, 23, 42, 0.12);
          box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        }}
      }}
      .msg {{
        display: flex;
        align-items: center;
        gap: 7px;
        min-width: 0;
        font-size: 12px;
        font-weight: 500;
        line-height: 1.35;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }}
      .dot {{
        width: 7px;
        height: 7px;
        border-radius: 999px;
        flex-shrink: 0;
        background: #e5a93c;
      }}
      .actions {{
        display: flex;
        align-items: center;
        gap: 4px;
        flex-shrink: 0;
      }}
      .switch-btn {{
        appearance: none;
        border: 1px solid rgba(229, 169, 60, 0.45);
        background: rgba(229, 169, 60, 0.16);
        color: #f0b84d;
        border-radius: 999px;
        padding: 4px 10px;
        font-size: 11.5px;
        font-weight: 600;
        line-height: 1.3;
        white-space: nowrap;
        cursor: pointer;
      }}
      @media (prefers-color-scheme: light) {{
        .switch-btn {{
          background: rgba(217, 130, 15, 0.12);
          border-color: rgba(217, 130, 15, 0.38);
          color: #b86b05;
        }}
      }}
      .switch-btn:hover:not(:disabled) {{
        filter: brightness(1.08);
      }}
      .switch-btn:disabled {{
        opacity: 0.65;
        cursor: default;
      }}
      .close-btn {{
        appearance: none;
        border: none;
        background: transparent;
        color: inherit;
        opacity: 0.58;
        width: 32px;
        height: 28px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        border-radius: 999px;
        font-size: 15px;
        line-height: 1;
        cursor: pointer;
      }}
      .close-btn:hover {{
        opacity: 0.92;
      }}
    `;
    const bar = document.createElement("div");
    bar.className = "bar";
    bar.setAttribute("role", "status");

    const msgWrap = document.createElement("div");
    msgWrap.className = "msg";
    const dot = document.createElement("span");
    dot.className = "dot";
    const text = document.createElement("span");
    text.textContent = {summary_json};
    msgWrap.appendChild(dot);
    msgWrap.appendChild(text);

    const actions = document.createElement("div");
    actions.className = "actions";
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "switch-btn";
    btn.textContent = {label_json};
    btn.addEventListener("click", (ev) => {{
      ev.preventDefault();
      ev.stopPropagation();
      if (btn.disabled) return;
      btn.disabled = true;
      btn.textContent = "正在切换…";
      const prevTitle = document.title || "";
      const cmdTitle = {cmd_prefix_json} + nonce;
      document.title = cmdTitle;
      setTimeout(() => {{
        try {{
          if (document.title === cmdTitle) document.title = prevTitle;
        }} catch (_) {{}}
      }}, 150);
    }});

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "close-btn";
    closeBtn.setAttribute("aria-label", "关闭提示");
    closeBtn.textContent = "×";
    closeBtn.addEventListener("click", (ev) => {{
      ev.preventDefault();
      ev.stopPropagation();
      if (host.parentNode) host.parentNode.removeChild(host);
    }});

    actions.appendChild(btn);
    actions.appendChild(closeBtn);
    bar.appendChild(msgWrap);
    bar.appendChild(actions);
    shadow.appendChild(style);
    shadow.appendChild(bar);
    root.appendChild(host);
    return true;
  }} catch (_) {{
    return false;
  }}
}})()"#
    )
}

#[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
pub static RESCUE_BAR_TRACKER: RescueBarTracker = RescueBarTracker::new();

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub struct BridgeRuntimeState {
    pub verify_cancelled: AtomicBool,
    pub main_status: AtomicU64,
    pub document_pending: AtomicBool,
    pub bridge_loading: AtomicBool,
    pub bridge_process_terminated: AtomicBool,
    pub bridge_origin_404: AtomicBool,
    pub bridge_interactive: AtomicBool,
    pub challenge: DocumentChallenge,
    pub post_challenge_navs: AtomicU64,
    pub eval_seq: AtomicU64,
    pub reload_epoch: AtomicU64,
    pub protocol_registered: OnceLock<()>,
    pub cached_bridge_ua: OnceLock<Mutex<String>>,
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
impl BridgeRuntimeState {
    pub const fn new() -> Self {
        Self {
            verify_cancelled: AtomicBool::new(false),
            main_status: AtomicU64::new(0),
            document_pending: AtomicBool::new(false),
            bridge_loading: AtomicBool::new(false),
            bridge_process_terminated: AtomicBool::new(false),
            bridge_origin_404: AtomicBool::new(false),
            bridge_interactive: AtomicBool::new(false),
            challenge: DocumentChallenge::new(),
            post_challenge_navs: AtomicU64::new(0),
            eval_seq: AtomicU64::new(1),
            reload_epoch: AtomicU64::new(0),
            protocol_registered: OnceLock::new(),
            cached_bridge_ua: OnceLock::new(),
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub static BRIDGE_RUNTIME_STATE: BridgeRuntimeState = BridgeRuntimeState::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rescue_bar_arms_only_valid_target_modes_and_consumes_nonce_once() {
        let tracker = RescueBarTracker::new();
        assert!(tracker.active().is_none());

        // Empty or unknown target modes do not arm an actionable button.
        assert!(tracker.set_rescue_bar(true, None, None, None).is_none());
        assert!(tracker.set_rescue_bar(true, Some(""), None, None).is_none());
        assert!(tracker
            .set_rescue_bar(true, Some("unknown_mode"), None, None)
            .is_none());

        let spec = tracker
            .set_rescue_bar(
                true,
                Some("ech_force_direct"),
                Some("切换内置直连重试"),
                Some("challenge_loop"),
            )
            .expect("expected armed rescue bar spec");
        assert_eq!(spec.target_mode, "ech_force_direct");
        assert_eq!(spec.label, "切换内置直连重试");
        assert_eq!(spec.reason, "challenge_loop");
        assert_eq!(tracker.active(), Some(spec.clone()));

        // Forged or mismatched title commands are rejected without disarming the real button.
        assert_eq!(
            tracker.consume_title_command("__lindo_rescue_switch__:forged"),
            None
        );
        assert!(tracker.active().is_some());

        // Matching nonce consumes and disarms atomically so duplicate clicks cannot double-switch.
        let cmd = format!("{RESCUE_TITLE_CMD_PREFIX}{}", spec.nonce);
        assert_eq!(
            tracker.consume_title_command(&cmd),
            Some("ech_force_direct".to_string())
        );
        assert!(tracker.active().is_none());
        assert_eq!(tracker.consume_title_command(&cmd), None);

        // Hiding (`visible == false`) disarms an active rescue button immediately.
        let spec2 = tracker
            .set_rescue_bar(true, Some("smart_auto"), None, None)
            .expect("smart_auto rescue");
        assert_eq!(spec2.label, "切换代理优先重试");
        assert!(tracker.set_rescue_bar(false, Some("smart_auto"), None, None).is_none());
        assert!(tracker.active().is_none());
        assert_eq!(
            tracker.consume_title_command(&format!("{RESCUE_TITLE_CMD_PREFIX}{}", spec2.nonce)),
            None
        );
    }
}
