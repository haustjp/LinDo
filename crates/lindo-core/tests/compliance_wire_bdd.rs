//! Official Linux.do Web 7-Category Golden Wire & Compliance Contract BDD Suite.
//!
//! Locks down every outbound Discourse request category that governs Cloudflare risk-control
//! hygiene and Connect / Trust-Level accuracy (`days_visited`, `topics_entered`, `posts_read`,
//! `time_read`) against official Linux.do Web browser behavior:
//!   1. Feed / Topic List (`GET /latest.json`, foreground vs background)
//!   2. Topic Visit Tracking (`GET /t/{id}.json?track_visit=true` vs passive `track_visit=false`)
//!   3. Reading Timings (`POST /topics/timings`, active present vs idle/background, 403/429 isolation)
//!   4. MessageBus Poll (`POST /message-bus/{client_id}/poll`, CORS header whitelist & isolation)
//!   5. Foreground Writes (`POST /posts.json`, zero 502 retry & strict foreground header hygiene)
//!   6. Compliance Invariants (near-expiry silent CF refresh permanently disabled, zero silent bypasses)
//!   7. Anti-Storm Reading Backoff Ceilings (`ReadingTimingBackoffDomain` + `ScreenTrackStateMachine`)

use std::collections::{BTreeMap, BTreeSet};

use lindo_core::discourse::step_discourse_op_with_batch;
use lindo_core::discourse::types::{DiscourseStepOutput, HttpRequestSpec, HttpResponseInput};
use lindo_core::domains::screentrack::{
    ReadingTimingBackoffDomain, ScreenTrackStateMachine,
};
use lindo_core::net::challenge_classify::{
    is_passive_background_poll_url, is_telemetry_poll_url,
};
use lindo_core::net::network_history::should_trigger_near_expiry_silent_refresh;
use serde_json::{json, Value};

/// Strict header whitelist for `step_discourse_op_with_batch` specs BEFORE `site_transport`
/// strips internal control headers (`X-LinDo-Referer`, `X-LinDo-Single-Attempt`).
/// Any unexpected custom header immediately fails the golden contract.
const ALLOWED_DISCOURSE_SPEC_HEADERS: &[&str] = &[
    "accept",
    "cache-control",
    "content-type",
    "discourse-background",
    "discourse-logged-in",
    "discourse-present",
    "discourse-track-view",
    "discourse-track-view-topic-id",
    "referer",
    "x-lindo-referer",
    "x-lindo-single-attempt",
    "x-requested-with",
    "x-silence-logger",
];

fn assert_spec_headers_strictly_allowlisted(req: &HttpRequestSpec) {
    let allow: BTreeSet<&str> = ALLOWED_DISCOURSE_SPEC_HEADERS.iter().copied().collect();
    for (k, v) in &req.headers {
        let lower = k.to_ascii_lowercase();
        assert!(
            allow.contains(lower.as_str()),
            "Unexpected non-allowlisted header `{k}: {v}` on {} {}",
            req.method,
            req.url
        );
        assert_ne!(
            lower, "user-agent",
            "Discourse request spec must never override native WebView User-Agent ({} {})",
            req.method, req.url
        );
    }
    if req.is_background && !req.url.contains("/topics/timings") {
        assert!(
            !req.headers
                .keys()
                .any(|k| k.eq_ignore_ascii_case("discourse-present")),
            "Non-timings background request MUST NEVER carry Discourse-Present ({} {})",
            req.method,
            req.url
        );
    }
}

fn first_http_step(scope: &str, op: &str, params: Value) -> HttpRequestSpec {
    match step_discourse_op_with_batch(Some(scope), op, &params, None, None, None) {
        DiscourseStepOutput::Http { request, .. } => {
            assert_spec_headers_strictly_allowlisted(&request);
            request
        }
        other => panic!("expected Http step for op `{op}`, got {other:?}"),
    }
}

#[test]
fn bdd_golden_cat1_feed_foreground_vs_background_wire_contract() {
    let fg = first_http_step(
        "golden_wire",
        "fetch_topic_feed",
        json!({ "route": "latest", "page": 0, "background": false }),
    );
    assert_eq!(fg.method, "GET");
    assert!(fg.url.starts_with("https://linux.do/latest.json"));
    assert!(!fg.is_background);
    assert!(!fg.headers.contains_key("Discourse-Background"));

    let bg = first_http_step(
        "golden_wire",
        "fetch_topic_feed",
        json!({ "route": "latest", "page": 0, "background": true }),
    );
    assert_eq!(bg.method, "GET");
    assert!(bg.is_background);
    assert!(!bg.headers.contains_key("Discourse-Present"));
}

#[test]
fn bdd_golden_cat2_topic_visit_tracking_governs_topics_entered_honestly() {
    // Foreground topic open: tracks visit honestly (`track_visit=true` + `Discourse-Track-View: 1`)
    let fg_open = first_http_step(
        "golden_wire",
        "fetch_topic_detail",
        json!({ "topicId": 3453576, "trackVisit": true, "background": false }),
    );
    assert_eq!(fg_open.method, "GET");
    assert!(fg_open.url.contains("/t/3453576.json"));
    assert!(fg_open.url.contains("track_visit=true"));
    assert!(!fg_open.is_background);
    assert_eq!(
        fg_open.headers.get("Discourse-Track-View").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        fg_open
            .headers
            .get("Discourse-Track-View-Topic-Id")
            .map(String::as_str),
        Some("3453576")
    );

    // Background / passive read MUST NEVER inflate `topics_entered`
    let bg_read = first_http_step(
        "golden_wire",
        "fetch_topic_detail",
        json!({ "topicId": 3453576, "trackVisit": true, "background": true }),
    );
    assert!(bg_read.is_background);
    assert!(!bg_read.url.contains("track_visit=true"));
    assert!(!bg_read.headers.contains_key("Discourse-Track-View"));
    assert!(!bg_read.headers.contains_key("Discourse-Track-View-Topic-Id"));
    assert!(!bg_read.headers.contains_key("Discourse-Present"));

    let bg_explicit_false = first_http_step(
        "golden_wire",
        "fetch_topic_detail",
        json!({ "topicId": 3453576, "trackVisit": true, "background": true, "alwaysSendTrackVisitParam": true }),
    );
    assert!(bg_explicit_false.url.contains("track_visit=false"));
    assert!(!bg_explicit_false.headers.contains_key("Discourse-Track-View"));
}

#[test]
fn bdd_golden_cat3_topics_timings_matches_official_linux_do_web_capture_exactly() {
    // 1. Active user (within 60s interaction window): exact match to official Chrome Linux.do capture
    let active = first_http_step(
        "golden_wire",
        "send_topic_timings",
        json!({
            "topicId": 3453576,
            "topicTimeMs": 1100,
            "timings": { "1": 1100 },
            "isPresent": true
        }),
    );
    assert_eq!(active.method, "POST");
    assert_eq!(active.url, "https://linux.do/topics/timings");
    assert!(active.is_background);
    assert_eq!(active.headers.get("Accept").map(String::as_str), Some("*/*"));
    assert_eq!(
        active.headers.get("X-LinDo-Referer").map(String::as_str),
        Some("https://linux.do/t/topic/3453576")
    );
    assert_eq!(
        active.headers.get("X-SILENCE-LOGGER").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        active.headers.get("Discourse-Logged-In").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        active.headers.get("Discourse-Present").map(String::as_str),
        Some("true")
    );
    let form = active.form.as_ref().expect("timings must send form body");
    assert_eq!(form.get("topic_id").map(String::as_str), Some("3453576"));
    assert_eq!(form.get("topic_time").map(String::as_str), Some("1100"));
    assert_eq!(form.get("timings[1]").map(String::as_str), Some("1100"));

    // 2. Idle / background user (`isPresent: false`): Discourse-Present MUST be omitted completely
    let idle = first_http_step(
        "golden_wire",
        "send_topic_timings",
        json!({
            "topicId": 3453576,
            "topicTimeMs": 1100,
            "timings": { "1": 1100 },
            "isPresent": false
        }),
    );
    assert!(idle.is_background);
    assert_eq!(idle.headers.get("Accept").map(String::as_str), Some("*/*"));
    assert_eq!(
        idle.headers.get("X-SILENCE-LOGGER").map(String::as_str),
        Some("true")
    );
    assert!(
        !idle.headers.contains_key("Discourse-Present"),
        "Idle/background POST /topics/timings must omit Discourse-Present entirely (never emit false)"
    );

    // 3. Challenge 403 propagates cfRay / cfMitigated / contentType for accurate diagnostics
    let step1 = step_discourse_op_with_batch(
        Some("golden_wire"),
        "send_topic_timings",
        &json!({
            "topicId": 3453576,
            "topicTimeMs": 1100,
            "timings": { "1": 1100 },
            "isPresent": true
        }),
        None,
        None,
        None,
    );
    let next_state = match step1 {
        DiscourseStepOutput::Http { next_state, .. } => next_state,
        other => panic!("expected Http step, got {other:?}"),
    };
    let mut resp_headers = BTreeMap::new();
    resp_headers.insert("cf-ray".to_string(), "9f00112233-NRT".to_string());
    resp_headers.insert("cf-mitigated".to_string(), "challenge".to_string());
    resp_headers.insert("content-type".to_string(), "text/html; charset=UTF-8".to_string());
    let done = step_discourse_op_with_batch(
        Some("golden_wire"),
        "send_topic_timings",
        &json!({
            "topicId": 3453576,
            "topicTimeMs": 1100,
            "timings": { "1": 1100 },
            "isPresent": true
        }),
        Some(&next_state),
        Some(&HttpResponseInput {
            status: 403,
            body: "<!DOCTYPE html><title>Just a moment...</title>".to_string(),
            is_challenge: true,
            headers: resp_headers,
            ..Default::default()
        }),
        None,
    );
    match done {
        DiscourseStepOutput::Done { data } => {
            assert_eq!(data["ok"], false);
            assert_eq!(data["isChallenge"], true);
            assert_eq!(data["transientError"], false);
            assert_eq!(data["cfRay"], "9f00112233-NRT");
            assert_eq!(data["cfMitigated"], "challenge");
            assert_eq!(data["contentType"], "text/html; charset=UTF-8");
        }
        other => panic!("expected Done outcome, got {other:?}"),
    }
}

#[test]
fn bdd_golden_cat4_message_bus_uses_canonical_headers_and_is_classified_as_telemetry() {
    let mb = first_http_step(
        "golden_wire",
        "poll_message_bus",
        json!({
            "clientId": "goldenclient123",
            "channels": { "/notification/42": 10 }
        }),
    );
    assert_eq!(mb.method, "POST");
    assert_eq!(
        mb.url,
        "https://linux.do/message-bus/goldenclient123/poll?dlp=t"
    );
    assert!(mb.is_background);
    assert_eq!(
        mb.headers.get("X-SILENCE-LOGGER").map(String::as_str),
        Some("true")
    );
    assert!(
        !mb.headers.contains_key("X-Silence-Logger"),
        "Must use canonical uppercase X-SILENCE-LOGGER"
    );
    assert!(!mb.headers.contains_key("Discourse-Present"));
    assert!(is_telemetry_poll_url(&mb.url));
    assert!(is_passive_background_poll_url(&mb.method, &mb.url));
}

#[test]
fn bdd_golden_cat5_foreground_write_is_strictly_foreground_and_never_retries_502() {
    let reply = first_http_step(
        "golden_wire",
        "create_reply",
        json!({
            "topicId": 3453576,
            "raw": "Compliance golden test reply"
        }),
    );
    assert_eq!(reply.method, "POST");
    assert_eq!(reply.url, "https://linux.do/posts.json");
    assert!(!reply.is_background);
    assert!(!reply.headers.contains_key("Discourse-Background"));

    // Verify 502 on POST /posts.json terminates with an Error rather than retrying (zero duplicate posts)
    let step1 = step_discourse_op_with_batch(
        Some("golden_wire"),
        "create_reply",
        &json!({ "topicId": 3453576, "raw": "No duplicate retry" }),
        None,
        None,
        None,
    );
    let next_state = match step1 {
        DiscourseStepOutput::Http { next_state, .. } => next_state,
        other => panic!("expected Http step, got {other:?}"),
    };
    let step2 = step_discourse_op_with_batch(
        Some("golden_wire"),
        "create_reply",
        &json!({ "topicId": 3453576, "raw": "No duplicate retry" }),
        Some(&next_state),
        Some(&HttpResponseInput {
            status: 502,
            body: "Bad Gateway".to_string(),
            ..Default::default()
        }),
        None,
    );
    assert!(
        matches!(step2, DiscourseStepOutput::Error { .. }),
        "POST /posts.json 502 MUST fail cleanly without auto-retry"
    );
}

#[test]
fn bdd_golden_cat6_and_cat7_compliance_invariants_and_anti_storm_timings_backoff() {
    // 1. Proactive near-expiry cf_clearance silent refresh MUST remain permanently disabled
    for age_secs in [Some(3600), Some(38_000), Some(43_200), Some(90_000), None] {
        assert!(
            !should_trigger_near_expiry_silent_refresh(age_secs, 0, false),
            "Near-expiry silent CF refresh must ALWAYS be disabled (age={age_secs:?})"
        );
    }

    // 2. Anti-storm: repeated 403/429 hits on POST /topics/timings escalate 120s -> 240s -> 300s
    let mut backoff = ReadingTimingBackoffDomain::default();
    let d1 = backoff.record(42, 100_000);
    let d2 = backoff.record(42, 230_000);
    let d3 = backoff.record(42, 480_000);
    assert_eq!(d1, 120_000);
    assert_eq!(d2, 240_000);
    assert_eq!(d3, 300_000);
    assert!(backoff.remaining(42, 500_000) > 0);
    // Healthy 200 immediately resets backoff so genuine reading resumes without penalty
    backoff.reset();
    assert_eq!(backoff.remaining(42, 500_000), 0);

    // 3. Confirmed remote CF 403 challenges surface the restrained manual verify hint ONLY on the 3rd hit
    //    (never auto-popup, never hidden background refresh) and reset cleanly on healthy 200 or network switch.
    let mut sm = ScreenTrackStateMachine::default();
    assert!(!sm.note_timings_hard_challenge(Some("cf_tok_a"), "net_sig_a", 10_000));
    assert!(!sm.reading_sync_verify_needed);
    assert!(!sm.note_timings_hard_challenge(Some("cf_tok_a"), "net_sig_a", 20_000));
    assert!(!sm.reading_sync_verify_needed);
    assert!(sm.note_timings_hard_challenge(Some("cf_tok_a"), "net_sig_a", 30_000));
    assert!(sm.reading_sync_verify_needed);
    sm.note_timings_healthy();
    assert_eq!(sm.consecutive_timings_hard_challenges, 0);
    assert!(!sm.has_unresolved_timings_challenge);
    assert!(!sm.reading_sync_verify_needed);
}
