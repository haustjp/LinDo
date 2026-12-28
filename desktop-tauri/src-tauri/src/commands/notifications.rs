// @contract
// Owned state:    MACOS_NOTIF_APP_HANDLE & PENDING_OPEN_MESSAGES_TAB (cold-start click slot, SafeMutex)
// Inputs/Events:  evaluate_and_notify_messages, reset_local_notification_state, take_pending_open_messages_tab, register_macos_notification_click_handler
// Forbidden:      duplicating unread delta/dedup policy here (delegates strictly to lindo_core::net::command_dispatch)
// Log tag:        [desktop.commands.notifications]
// Targeted test:  cargo test --manifest-path desktop-tauri/src-tauri/Cargo.toml --locked

use lindo_core::sync::SafeMutex;
use serde_json::{json, Value};
#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};
#[cfg(target_os = "macos")]
use std::os::raw::c_char;
use std::process::Stdio;
use std::sync::OnceLock;
#[cfg(target_os = "macos")]
use tauri::Emitter;

#[cfg(target_os = "macos")]
static MACOS_NOTIF_APP_HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();

static PENDING_OPEN_MESSAGES_TAB: OnceLock<SafeMutex<Option<String>>> = OnceLock::new();

fn pending_tab_slot() -> &'static SafeMutex<Option<String>> {
    PENDING_OPEN_MESSAGES_TAB.get_or_init(|| SafeMutex::new(None))
}

pub(crate) fn normalize_route_tab(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pm" => "pm".to_string(),
        "chat" => "chat".to_string(),
        _ => "notifications".to_string(),
    }
}

pub(crate) fn store_pending_open_messages_tab(route_tab: &str) -> String {
    let clean = normalize_route_tab(route_tab);
    let Ok(mut slot) = pending_tab_slot().lock();
    *slot = Some(clean.clone());
    clean
}

pub(crate) fn take_pending_open_messages_tab_inner() -> Option<String> {
    let Ok(mut slot) = pending_tab_slot().lock();
    slot.take()
}

#[cfg(target_os = "macos")]
extern "C" {
    fn lindo_macos_set_notification_click_callback(cb: Option<extern "C" fn(*const c_char)>);
    fn lindo_macos_request_notification_permission();
    fn lindo_macos_show_local_notification(
        title_utf8: *const c_char,
        body_utf8: *const c_char,
        route_tab_utf8: *const c_char,
    ) -> bool;
}

#[cfg(target_os = "macos")]
extern "C" fn on_macos_notification_clicked(route_tab_ptr: *const c_char) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let route_tab = if route_tab_ptr.is_null() {
            "notifications".to_string()
        } else {
            unsafe { CStr::from_ptr(route_tab_ptr) }
                .to_string_lossy()
                .to_string()
        };
        let clean_tab = store_pending_open_messages_tab(&route_tab);
        if let Some(app) = MACOS_NOTIF_APP_HANDLE.get() {
            crate::focus_main_window(app);
            let _ = app.emit("lindo://open-messages-tab", json!({ "routeTab": clean_tab }));
        }
    }));
}

pub fn register_macos_notification_click_handler(app: tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = MACOS_NOTIF_APP_HANDLE.set(app);
        unsafe {
            lindo_macos_set_notification_click_callback(Some(on_macos_notification_clicked));
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
    }
}

/// Escapes XML/Pango markup metacharacters and strips XML 1.0 illegal control characters
/// (`0x00..=0x08`, `0x0B`, `0x0C`, `0x0E..=0x1F`) so both Windows WinRT Toast XML and
/// Linux `notify-send` Pango markup render safely without injection or silent drops.
#[allow(dead_code)]
pub(crate) fn escape_markup_and_strip_ctrl(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        let code = ch as u32;
        if (code <= 0x08) || code == 0x0B || code == 0x0C || (0x0E..=0x1F).contains(&code) || code == 0x7F {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn dispatch_os_local_notification(title: String, body: String, route_tab: String) {
    if title.trim().is_empty() && body.trim().is_empty() {
        return;
    }

    #[cfg(target_os = "macos")]
    {
        let c_title = CString::new(title.replace('\0', "")).ok();
        let c_body = CString::new(body.replace('\0', "")).ok();
        let c_route = CString::new(route_tab.replace('\0', "")).ok();
        let handled = match (c_title.as_ref(), c_body.as_ref(), c_route.as_ref()) {
            (Some(t), Some(b), Some(r)) => unsafe {
                lindo_macos_show_local_notification(t.as_ptr(), b.as_ptr(), r.as_ptr())
            },
            _ => false,
        };
        if !handled {
            // Unbundled `cargo run` dev fallback via AppleScript (pass title/body as argv, zero string interpolation).
            // Wait synchronously inside spawn_blocking so no <defunct> zombie child is leaked.
            let _ = std::process::Command::new("osascript")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .arg("-e")
                .arg("on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run")
                .arg("--")
                .arg(&title)
                .arg(&body)
                .status();
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = route_tab;
        let xml = format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
            escape_markup_and_strip_ctrl(&title),
            escape_markup_and_strip_ctrl(&body)
        );
        let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml($env:LINDO_TOAST_XML)
$toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('do.linux.lindo').Show($toast)
"#;
        let _ = std::process::Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
            .env("LINDO_TOAST_XML", xml)
            .status();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = route_tab;
        let safe_title: String = title
            .chars()
            .filter(|ch| {
                let code = *ch as u32;
                !(code <= 0x08 || code == 0x0B || code == 0x0C || (0x0E..=0x1F).contains(&code) || code == 0x7F)
            })
            .collect();
        let safe_body = escape_markup_and_strip_ctrl(&body);
        let _ = std::process::Command::new("notify-send")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .args(["-a", "Lindo", "--", &safe_title, &safe_body])
            .status();
    }
}

#[tauri::command]
pub async fn evaluate_and_notify_messages(
    _app: tauri::AppHandle,
    payload: Value,
) -> Result<Value, String> {
    let mut obj = payload.as_object().cloned().unwrap_or_default();
    #[cfg(target_os = "macos")]
    {
        let has_owner = obj
            .get("owner")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        if has_owner && enabled {
            unsafe {
                lindo_macos_request_notification_permission();
            }
        }
    }
    obj.insert("scope".to_string(), json!("desktop"));
    let decision = lindo_core::net::command_dispatch::dispatch_sync_command(
        "ug_local_notify_evaluate",
        &Value::Object(obj),
    )
    .unwrap_or_else(|| json!({ "shouldNotify": false, "reason": "unavailable" }));

    if decision
        .get("shouldNotify")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        let title = decision
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Lindo · 新消息")
            .to_string();
        let body = decision
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let route_tab = decision
            .get("routeTab")
            .and_then(Value::as_str)
            .unwrap_or("notifications")
            .to_string();
        tauri::async_runtime::spawn_blocking(move || {
            dispatch_os_local_notification(title, body, route_tab);
        });
    }

    Ok(decision)
}

#[tauri::command]
pub async fn reset_local_notification_state() -> Result<(), String> {
    let _ = lindo_core::net::command_dispatch::dispatch_sync_command(
        "ug_local_notify_reset",
        &json!({ "scope": "desktop" }),
    );
    let _ = take_pending_open_messages_tab_inner();
    Ok(())
}

#[tauri::command]
pub async fn take_pending_open_messages_tab() -> Result<Option<String>, String> {
    Ok(take_pending_open_messages_tab_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_markup_strips_xml_illegal_ctrl_and_escapes_pango_xml() {
        let raw = "Hello\x00\x07\x0B<a href=\"x\">A & 'B'</a>\nline2";
        assert_eq!(
            escape_markup_and_strip_ctrl(raw),
            "Hello&lt;a href=&quot;x&quot;&gt;A &amp; &apos;B&apos;&lt;/a&gt;\nline2"
        );
    }

    #[test]
    fn pending_open_messages_tab_normalizes_and_consumes_once() {
        let _ = take_pending_open_messages_tab_inner();
        assert_eq!(store_pending_open_messages_tab("PM"), "pm");
        assert_eq!(take_pending_open_messages_tab_inner().as_deref(), Some("pm"));
        assert_eq!(take_pending_open_messages_tab_inner(), None);

        assert_eq!(store_pending_open_messages_tab("invalid"), "notifications");
        assert_eq!(
            take_pending_open_messages_tab_inner().as_deref(),
            Some("notifications")
        );
        assert_eq!(take_pending_open_messages_tab_inner(), None);
    }
}
