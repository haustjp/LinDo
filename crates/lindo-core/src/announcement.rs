use serde_json::{json, Value};

pub const MAX_ANNOUNCEMENT_BYTES: usize = 16_384;
pub const MAX_DISMISSED_ANNOUNCEMENT_IDS: usize = 32;

const ALLOWED_TOP_LEVEL_KEYS: &[&str] = &[
    "schemaVersion",
    "enabled",
    "id",
    "display",
    "level",
    "title",
    "body",
    "topicId",
    "actionText",
    "minVersion",
    "maxVersion",
    "platforms",
    "startsAt",
    "endsAt",
];

const ALLOWED_PLATFORMS: &[&str] = &[
    "macos",
    "windows",
    "linux",
    "android",
    "harmony",
    "ios",
    "desktop",
    "mobile",
    "all",
];

fn inactive_response(reason: &str) -> Value {
    json!({
        "active": false,
        "reason": reason,
        "id": "",
        "display": "banner",
        "level": "info",
        "title": "",
        "body": "",
        "topicId": 0,
        "actionText": ""
    })
}

fn is_forbidden_bidi_or_ctrl(ch: char, allow_newline: bool) -> bool {
    if allow_newline && ch == '\n' {
        return false;
    }
    let code = ch as u32;
    code <= 0x1F
        || code == 0x7F
        || (0x202A..=0x202E).contains(&code)
        || (0x2066..=0x2069).contains(&code)
}

fn is_valid_announcement_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedSemver {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<String>,
}

fn parse_semver(raw: &str) -> Option<ParsedSemver> {
    let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, pre_opt) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let mut pre = Vec::new();
    if let Some(p) = pre_opt {
        if p.is_empty() {
            return None;
        }
        for seg in p.split('.') {
            if seg.is_empty()
                || !seg
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return None;
            }
            pre.push(seg.to_string());
        }
    }
    Some(ParsedSemver {
        major,
        minor,
        patch,
        pre,
    })
}

fn cmp_semver(a: &ParsedSemver, b: &ParsedSemver) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch)) {
        Ordering::Equal => {}
        non_eq => return non_eq,
    }
    match (a.pre.is_empty(), b.pre.is_empty()) {
        (true, true) => Ordering::Equal,
        // Normal release > pre-release (e.g. 1.2.6 > 1.2.6-beta.3)
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (sa, sb) in a.pre.iter().zip(b.pre.iter()) {
                let ord = match (sa.parse::<u64>(), sb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => sa.cmp(sb),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            a.pre.len().cmp(&b.pre.len())
        }
    }
}

/// Parses strict `YYYY-MM-DDTHH:MM:SSZ` UTC timestamps into Unix epoch milliseconds.
pub fn parse_strict_utc_timestamp_ms(raw: &str) -> Option<i64> {
    let b = raw.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let year = raw[0..4].parse::<i32>().ok()?;
    let month = raw[5..7].parse::<u32>().ok()?;
    let day = raw[8..10].parse::<u32>().ok()?;
    let hour = raw[11..13].parse::<u32>().ok()?;
    let minute = raw[14..16].parse::<u32>().ok()?;
    let second = raw[17..19].parse::<u32>().ok()?;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap {
                29
            } else {
                28
            }
        }
        _ => return None,
    };
    if day < 1 || day > max_day {
        return None;
    }
    // Howard Hinnant's civil-from-days inverse (`days_from_civil`)
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = (era as i64) * 146_097 + (doe as i64) - 719_468;
    let secs = days
        .checked_mul(86_400)?
        .checked_add((hour as i64) * 3_600 + (minute as i64) * 60 + (second as i64))?;
    secs.checked_mul(1_000)
}

fn platform_matches(entry: &str, current_platform: &str) -> bool {
    let e = entry.trim().to_ascii_lowercase();
    let cur = current_platform.trim().to_ascii_lowercase();
    match e.as_str() {
        "all" => true,
        "desktop" => matches!(cur.as_str(), "macos" | "windows" | "linux"),
        "mobile" => matches!(cur.as_str(), "android" | "harmony" | "harmonyos" | "ohos" | "ios"),
        "harmony" => matches!(cur.as_str(), "harmony" | "harmonyos" | "ohos"),
        _ => e == cur,
    }
}

pub fn record_dismissed_announcement_id(list: &mut Vec<String>, id: &str) -> bool {
    let clean = id.trim();
    if !is_valid_announcement_id(clean) {
        return false;
    }
    list.retain(|existing| existing != clean);
    list.push(clean.to_string());
    if list.len() > MAX_DISMISSED_ANNOUNCEMENT_IDS {
        let excess = list.len() - MAX_DISMISSED_ANNOUNCEMENT_IDS;
        list.drain(0..excess);
    }
    true
}

/// Canonical single-track evaluator for `website/public/announcement.json`.
///
/// Security & phishing guardrails:
/// - Rejects payloads > 16 KB, unknown keys (including any arbitrary `url`), control characters,
///   and Unicode bidi-override characters.
/// - Never accepts external URLs or HTML: only plain text (`title`, `body`) plus an optional
///   positive integer `topicId` pointing to an internal `linux.do` topic.
pub fn evaluate_announcement_command(args: &Value) -> Value {
    let raw_json = args
        .get("rawJson")
        .and_then(Value::as_str)
        .unwrap_or("");
    if raw_json.len() > MAX_ANNOUNCEMENT_BYTES {
        return inactive_response("invalid:oversized");
    }
    if raw_json.trim().is_empty() {
        return inactive_response("invalid:empty");
    }
    let Ok(root_val) = serde_json::from_str::<Value>(raw_json) else {
        return inactive_response("invalid:json");
    };
    let Some(root) = root_val.as_object() else {
        return inactive_response("invalid:not_object");
    };
    for key in root.keys() {
        if !ALLOWED_TOP_LEVEL_KEYS.contains(&key.as_str()) {
            return inactive_response("invalid:unknown_key");
        }
    }
    if root.get("schemaVersion").and_then(Value::as_i64) != Some(1)
        || root.get("schemaVersion").is_some_and(Value::is_boolean)
    {
        return inactive_response("invalid:schema_version");
    }
    let Some(enabled) = root.get("enabled").and_then(Value::as_bool) else {
        return inactive_response("invalid:enabled");
    };
    if !enabled {
        return inactive_response("disabled");
    }

    let id = root
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if !is_valid_announcement_id(id) {
        return inactive_response("invalid:id");
    }

    let display = root
        .get("display")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if !matches!(display, "modal" | "banner") {
        return inactive_response("invalid:display");
    }

    let level = match root.get("level") {
        None => "info",
        Some(v) => match v.as_str().map(str::trim) {
            Some("info") => "info",
            Some("warning") => "warning",
            _ => return inactive_response("invalid:level"),
        },
    };

    let Some(raw_title) = root.get("title").and_then(Value::as_str) else {
        return inactive_response("invalid:title");
    };
    if raw_title.chars().any(|c| is_forbidden_bidi_or_ctrl(c, false)) {
        return inactive_response("invalid:title_chars");
    }
    let title = raw_title.trim();
    let title_chars = title.chars().count();
    if title_chars == 0 || title_chars > 80 {
        return inactive_response("invalid:title_len");
    }

    let Some(raw_body) = root.get("body").and_then(Value::as_str) else {
        return inactive_response("invalid:body");
    };
    let normalized_body = raw_body.replace("\r\n", "\n");
    if normalized_body
        .chars()
        .any(|c| is_forbidden_bidi_or_ctrl(c, true))
    {
        return inactive_response("invalid:body_chars");
    }
    let body = normalized_body.trim();
    let body_chars = body.chars().count();
    if body_chars == 0 || body_chars > 600 {
        return inactive_response("invalid:body_len");
    }

    let topic_id: i64 = match root.get("topicId") {
        None | Some(Value::Null) => 0,
        Some(v) => {
            if v.is_boolean() {
                return inactive_response("invalid:topic_id");
            }
            let Some(n) = v.as_i64() else {
                return inactive_response("invalid:topic_id");
            };
            if !(0..=2_147_483_647).contains(&n) {
                return inactive_response("invalid:topic_id");
            }
            n
        }
    };

    let action_text = match root.get("actionText") {
        None | Some(Value::Null) => String::new(),
        Some(v) => {
            let Some(s) = v.as_str() else {
                return inactive_response("invalid:action_text");
            };
            if s.chars().any(|c| is_forbidden_bidi_or_ctrl(c, false)) {
                return inactive_response("invalid:action_text_chars");
            }
            let trimmed = s.trim();
            if trimmed.chars().count() > 24 {
                return inactive_response("invalid:action_text_len");
            }
            trimmed.to_string()
        }
    };
    let resolved_action_text = if topic_id > 0 && action_text.is_empty() {
        "查看详情".to_string()
    } else if topic_id > 0 {
        action_text
    } else {
        String::new()
    };

    let starts_at_ms = match root.get("startsAt") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let Some(s) = v.as_str().map(str::trim) else {
                return inactive_response("invalid:starts_at");
            };
            if s.is_empty() {
                None
            } else {
                let Some(ts) = parse_strict_utc_timestamp_ms(s) else {
                    return inactive_response("invalid:starts_at");
                };
                Some(ts)
            }
        }
    };
    let ends_at_ms = match root.get("endsAt") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let Some(s) = v.as_str().map(str::trim) else {
                return inactive_response("invalid:ends_at");
            };
            if s.is_empty() {
                None
            } else {
                let Some(ts) = parse_strict_utc_timestamp_ms(s) else {
                    return inactive_response("invalid:ends_at");
                };
                Some(ts)
            }
        }
    };
    if let (Some(st), Some(et)) = (starts_at_ms, ends_at_ms) {
        if et <= st {
            return inactive_response("invalid:window");
        }
    }

    let min_ver = match root.get("minVersion") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let Some(s) = v.as_str().map(str::trim) else {
                return inactive_response("invalid:min_version");
            };
            if s.is_empty() {
                None
            } else {
                let Some(pv) = parse_semver(s) else {
                    return inactive_response("invalid:min_version");
                };
                Some(pv)
            }
        }
    };
    let max_ver = match root.get("maxVersion") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let Some(s) = v.as_str().map(str::trim) else {
                return inactive_response("invalid:max_version");
            };
            if s.is_empty() {
                None
            } else {
                let Some(pv) = parse_semver(s) else {
                    return inactive_response("invalid:max_version");
                };
                Some(pv)
            }
        }
    };

    if let Some(platforms_val) = root.get("platforms") {
        if !platforms_val.is_null() {
            let Some(arr) = platforms_val.as_array() else {
                return inactive_response("invalid:platforms");
            };
            let mut valid_entries = Vec::with_capacity(arr.len());
            for item in arr {
                let Some(p) = item.as_str().map(|s| s.trim().to_ascii_lowercase()) else {
                    return inactive_response("invalid:platforms");
                };
                if !ALLOWED_PLATFORMS.contains(&p.as_str()) {
                    return inactive_response("invalid:platforms");
                }
                valid_entries.push(p);
            }
            let current_platform = args
                .get("platform")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if !valid_entries.is_empty()
                && !current_platform.is_empty()
                && !valid_entries
                    .iter()
                    .any(|entry| platform_matches(entry, current_platform))
            {
                return inactive_response("platform_mismatch");
            }
        }
    }

    if min_ver.is_some() || max_ver.is_some() {
        let app_ver_str = args
            .get("appVersion")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if let Some(cur_ver) = parse_semver(app_ver_str) {
            if let Some(ref min_v) = min_ver {
                if cmp_semver(&cur_ver, min_v) == std::cmp::Ordering::Less {
                    return inactive_response("version_below_min");
                }
            }
            if let Some(ref max_v) = max_ver {
                if cmp_semver(&cur_ver, max_v) == std::cmp::Ordering::Greater {
                    return inactive_response("version_above_max");
                }
            }
        }
    }

    let now_ms = args
        .get("nowEpochMs")
        .and_then(Value::as_i64)
        .filter(|&n| n > 0);
    if let Some(now) = now_ms {
        if let Some(st) = starts_at_ms {
            if now < st {
                return inactive_response("not_started");
            }
        }
        if let Some(et) = ends_at_ms {
            if now >= et {
                return inactive_response("expired");
            }
        }
    }

    if let Some(dismissed) = args.get("dismissedIds").and_then(Value::as_array) {
        if dismissed
            .iter()
            .filter_map(Value::as_str)
            .any(|d| d.trim() == id)
        {
            return inactive_response("dismissed");
        }
    }

    json!({
        "active": true,
        "reason": "ok",
        "id": id,
        "display": display,
        "level": level,
        "title": title,
        "body": body,
        "topicId": topic_id,
        "actionText": resolved_action_text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_enabled_manifest(display: &str) -> Value {
        json!({
            "schemaVersion": 1,
            "enabled": true,
            "id": "2026-12-31-proxy-first",
            "display": display,
            "level": "info",
            "title": "默认网络策略更新说明",
            "body": "本版本起默认启用「代理优先」。\n配合固定节点代理可稳定同步阅读进度。",
            "topicId": 3328943,
            "actionText": "查看说明",
            "minVersion": "1.2.6-beta.3",
            "maxVersion": "",
            "platforms": ["macos", "android", "harmony"],
            "startsAt": "2026-12-30T00:00:00Z",
            "endsAt": "2027-02-01T00:00:00Z"
        })
    }

    #[test]
    fn disabled_manifest_returns_inactive_immediately() {
        let raw = json!({
            "schemaVersion": 1,
            "enabled": false,
            "id": "2026-12-31-proxy-first",
            "display": "banner",
            "level": "info",
            "title": "占位标题",
            "body": "占位内容"
        })
        .to_string();
        let res = evaluate_announcement_command(&json!({
            "rawJson": raw,
            "platform": "macos",
            "appVersion": "1.2.6-beta.3",
            "nowEpochMs": 1_798_650_000_000_i64,
            "dismissedIds": []
        }));
        assert_eq!(res["active"], false);
        assert_eq!(res["reason"], "disabled");
    }

    #[test]
    fn evaluates_modal_and_banner_modes_and_dismissed_ids() {
        for mode in ["modal", "banner"] {
            let raw = sample_enabled_manifest(mode).to_string();
            let active = evaluate_announcement_command(&json!({
                "rawJson": raw,
                "platform": "android",
                "appVersion": "1.2.6-preview.20261231.0200",
                "nowEpochMs": parse_strict_utc_timestamp_ms("2026-12-31T01:30:00Z").unwrap(),
                "dismissedIds": ["older-id"]
            }));
            assert_eq!(active["active"], true);
            assert_eq!(active["display"], mode);
            assert_eq!(active["topicId"], 3328943);
            assert_eq!(active["actionText"], "查看说明");

            let dismissed = evaluate_announcement_command(&json!({
                "rawJson": raw,
                "platform": "android",
                "appVersion": "1.2.6",
                "nowEpochMs": parse_strict_utc_timestamp_ms("2026-12-31T01:30:00Z").unwrap(),
                "dismissedIds": ["2026-12-31-proxy-first"]
            }));
            assert_eq!(dismissed["active"], false);
            assert_eq!(dismissed["reason"], "dismissed");
        }
    }

    #[test]
    fn filters_by_platform_version_and_time_window() {
        let raw = sample_enabled_manifest("banner").to_string();
        let now_in_window = parse_strict_utc_timestamp_ms("2026-12-31T01:30:00Z").unwrap();

        let win_mismatch = evaluate_announcement_command(&json!({
            "rawJson": raw,
            "platform": "windows",
            "appVersion": "1.2.6",
            "nowEpochMs": now_in_window,
            "dismissedIds": []
        }));
        assert_eq!(win_mismatch["active"], false);
        assert_eq!(win_mismatch["reason"], "platform_mismatch");

        let old_ver = evaluate_announcement_command(&json!({
            "rawJson": raw,
            "platform": "macos",
            "appVersion": "1.2.5",
            "nowEpochMs": now_in_window,
            "dismissedIds": []
        }));
        assert_eq!(old_ver["active"], false);
        assert_eq!(old_ver["reason"], "version_below_min");

        let expired = evaluate_announcement_command(&json!({
            "rawJson": raw,
            "platform": "harmony",
            "appVersion": "1.2.6",
            "nowEpochMs": parse_strict_utc_timestamp_ms("2027-02-01T00:00:00Z").unwrap(),
            "dismissedIds": []
        }));
        assert_eq!(expired["active"], false);
        assert_eq!(expired["reason"], "expired");
    }

    #[test]
    fn rejects_external_urls_bidi_chars_and_oversized_payloads() {
        let mut with_url = sample_enabled_manifest("modal");
        with_url["url"] = json!("https://evil.example.com");
        let res_url = evaluate_announcement_command(&json!({
            "rawJson": with_url.to_string(),
            "platform": "macos",
            "appVersion": "1.2.6"
        }));
        assert_eq!(res_url["active"], false);
        assert_eq!(res_url["reason"], "invalid:unknown_key");

        let mut with_bidi = sample_enabled_manifest("banner");
        with_bidi["body"] = json!("正常文本\u{202e}钓鱼文本");
        let res_bidi = evaluate_announcement_command(&json!({
            "rawJson": with_bidi.to_string(),
            "platform": "macos",
            "appVersion": "1.2.6"
        }));
        assert_eq!(res_bidi["active"], false);
        assert_eq!(res_bidi["reason"], "invalid:body_chars");

        let oversized = " ".repeat(MAX_ANNOUNCEMENT_BYTES + 1);
        let res_big = evaluate_announcement_command(&json!({ "rawJson": oversized }));
        assert_eq!(res_big["active"], false);
        assert_eq!(res_big["reason"], "invalid:oversized");
    }

    #[test]
    fn record_dismissed_dedupes_and_caps_at_32() {
        let mut ids = Vec::new();
        for i in 0..40 {
            assert!(record_dismissed_announcement_id(&mut ids, &format!("ann-{i}")));
        }
        assert_eq!(ids.len(), MAX_DISMISSED_ANNOUNCEMENT_IDS);
        assert_eq!(ids.first().map(String::as_str), Some("ann-8"));
        assert!(record_dismissed_announcement_id(&mut ids, "ann-10"));
        assert_eq!(ids.len(), MAX_DISMISSED_ANNOUNCEMENT_IDS);
        assert_eq!(ids.last().map(String::as_str), Some("ann-10"));
    }
}
