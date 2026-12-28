//! BDD behavioral contracts for single-track Discourse MessageBus long-polling:
//! - Strict SSRF host allowlist & Discourse wire parsing (JSON array + chunked `|` frames)
//! - Zero blind cold-start probing before config discovery
//! - Cross-origin `X-Shared-Session-Key` account isolation
//! - Instant 404 circuit-breaker & 3-hit Cloudflare challenge suspension (never poisons browsing)
//! - Subdomain telemetry URL classification across `*.linux.do`, `*.ldstatic.com`, `*.idcflare.com`

use lindo_core::net::challenge_classify::{
    is_passive_background_poll_url, is_telemetry_poll_url,
};
use lindo_core::net::message_bus_policy::{
    is_allowed_message_bus_poll_url, parse_message_bus_response_body,
    validate_message_bus_base_url, MessageBusDispatchDecision, MessageBusEndpoint,
    MessageBusPolicyState, MessageBusPollOutcome, MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS,
    MESSAGE_BUS_EMPTY_GAP_MS, MESSAGE_BUS_MIN_EVENT_GAP_MS,
};

#[test]
fn bdd_message_bus_url_validation_rejects_untrusted_hosts_and_accepts_discourse_origins() {
    // Given: canonical same-origin and trusted Discourse/Linux.do polling origins
    assert_eq!(
        validate_message_bus_base_url("/"),
        Some(MessageBusEndpoint {
            base_url: "https://linux.do".to_string(),
            cross_origin: false,
        })
    );
    assert_eq!(
        validate_message_bus_base_url("https://www.linux.do/"),
        Some(MessageBusEndpoint {
            base_url: "https://linux.do".to_string(),
            cross_origin: false,
        })
    );
    assert_eq!(
        validate_message_bus_base_url("https://ping.linux.do/"),
        Some(MessageBusEndpoint {
            base_url: "https://ping.linux.do".to_string(),
            cross_origin: true,
        })
    );
    assert_eq!(
        validate_message_bus_base_url("https://mb.idcflare.com"),
        Some(MessageBusEndpoint {
            base_url: "https://mb.idcflare.com".to_string(),
            cross_origin: true,
        })
    );
    assert_eq!(
        validate_message_bus_base_url("https://bus.ldstatic.com/sub/"),
        Some(MessageBusEndpoint {
            base_url: "https://bus.ldstatic.com/sub".to_string(),
            cross_origin: true,
        })
    );

    // Then: untrusted domains, HTTP downgrade, userinfo, query/fragment, and path traversal MUST be rejected
    for bad in [
        "http://ping.linux.do",
        "https://evil.example.com",
        "https://linux.do.evil.com",
        "https://user:pass@ping.linux.do",
        "https://ping.linux.do/?a=1",
        "https://ping.linux.do/#frag",
        "https://ping.linux.do/../secret",
        "https://ping.linux.do:8443",
    ] {
        assert_eq!(
            validate_message_bus_base_url(bad),
            None,
            "Untrusted or malformed base URL must be rejected: {bad}"
        );
    }

    assert!(is_allowed_message_bus_poll_url(
        "https://ping.linux.do/message-bus/abc123/poll"
    ));
    assert!(is_allowed_message_bus_poll_url(
        "https://linux.do/message-bus/abc123/poll?dlp=t"
    ));
    assert!(!is_allowed_message_bus_poll_url(
        "https://evil.com/message-bus/abc123/poll"
    ));
    assert!(!is_allowed_message_bus_poll_url(
        "https://linux.do/admin/users.json"
    ));
}

#[test]
fn bdd_message_bus_parses_both_json_arrays_and_chunked_pipe_frames_and_rejects_cf_html() {
    // 1. Standard JSON array (Dont-Chunk: true)
    let plain = r#"[{"channel":"/notification/42","message_id":9,"data":{"unread_notifications":1}}]"#;
    let parsed_plain = parse_message_bus_response_body(plain).unwrap();
    assert_eq!(parsed_plain.len(), 1);
    assert_eq!(parsed_plain[0]["channel"], "/notification/42");

    // 2. Chunked MessageBus response separated by `\r\n|\r\n`
    let chunked = "[{\"channel\":\"/__status\",\"message_id\":-1,\"data\":{\"/notification/42\":9}}]\r\n|\r\n[{\"channel\":\"/notification/42\",\"message_id\":10,\"data\":{\"unread_notifications\":2}}]\r\n|\r\n";
    let parsed_chunked = parse_message_bus_response_body(chunked).unwrap();
    assert_eq!(parsed_chunked.len(), 2);
    assert_eq!(parsed_chunked[1]["message_id"], 10);

    // 3. Empty body -> empty array; Cloudflare HTML interstitial -> Err
    assert!(parse_message_bus_response_body("   ").unwrap().is_empty());
    assert!(parse_message_bus_response_body("<html><title>Just a moment...</title></html>").is_err());
    assert!(parse_message_bus_response_body("{\"error\":\"not array\"}").is_err());
}

#[test]
fn bdd_message_bus_circuit_breaks_404_immediately_and_suspends_after_3_cf_challenges_with_account_isolation() {
    let mut policy = MessageBusPolicyState::default();
    let t0: i64 = 1_770_000_000_000;

    // Given: cold start before HTML config discovery
    // Then: MUST NOT blindly dispatch requests
    assert_eq!(
        policy.can_poll_now("jedilus", t0),
        MessageBusDispatchDecision::Disabled {
            reason: "undiscovered"
        }
    );
    assert!(policy.fallback_polling_needed());

    // When: cross-origin MessageBus discovered WITHOUT shared_session_key
    policy.apply_discovered_config(Some("https://ping.linux.do"), None, "jedilus", t0);
    assert_eq!(
        policy.can_poll_now("jedilus", t0),
        MessageBusDispatchDecision::Disabled {
            reason: "missing_shared_session_key"
        }
    );

    // When: shared_session_key arrives for @jedilus
    policy.apply_discovered_config(
        Some("https://ping.linux.do"),
        Some("sk_jedilus_abc"),
        "jedilus",
        t0 + 100,
    );
    assert_eq!(
        policy.can_poll_now("jedilus", t0 + 100),
        MessageBusDispatchDecision::Allowed {
            base_url: "https://ping.linux.do".to_string(),
            cross_origin: true,
            shared_session_key: Some("sk_jedilus_abc".to_string()),
        }
    );
    // Another account MUST NEVER inherit @jedilus's shared_session_key!
    assert_eq!(
        policy.can_poll_now("other_user", t0 + 100),
        MessageBusDispatchDecision::Disabled {
            reason: "missing_shared_session_key"
        }
    );

    // When: long-poll succeeds with live events -> confirms live, relaxes fallback polling, enforces >=1.5s floor
    let ok_step = policy.record_poll_outcome(MessageBusPollOutcome::Success { had_messages: true }, t0 + 5_000);
    assert_eq!(ok_step.next_delay_ms, MESSAGE_BUS_MIN_EVENT_GAP_MS);
    assert!(!ok_step.suspended);
    assert!(!policy.fallback_polling_needed());

    let empty_step = policy.record_poll_outcome(MessageBusPollOutcome::Success { had_messages: false }, t0 + 30_000);
    assert_eq!(empty_step.next_delay_ms, MESSAGE_BUS_EMPTY_GAP_MS);

    // When: 3 consecutive Cloudflare challenges hit MessageBus -> escalates 60s -> 180s -> suspends on #3
    let c1 = policy.record_poll_outcome(
        MessageBusPollOutcome::ChallengeOrRateLimit { retry_after_ms: None },
        t0 + 40_000,
    );
    assert_eq!(c1.next_delay_ms, MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS[0]);
    assert!(!c1.suspended);
    assert!(policy.fallback_polling_needed());

    let c2 = policy.record_poll_outcome(
        MessageBusPollOutcome::ChallengeOrRateLimit { retry_after_ms: None },
        t0 + 110_000,
    );
    assert_eq!(c2.next_delay_ms, MESSAGE_BUS_CHALLENGE_BACKOFF_STEPS_MS[1]);
    assert!(!c2.suspended);

    let c3 = policy.record_poll_outcome(
        MessageBusPollOutcome::ChallengeOrRateLimit { retry_after_ms: None },
        t0 + 300_000,
    );
    assert!(c3.suspended);
    assert_eq!(
        policy.can_poll_now("jedilus", t0 + 301_000),
        MessageBusDispatchDecision::Disabled {
            reason: "challenge_suspended"
        }
    );

    // When: verification passes -> challenge suspension clears cleanly
    policy.on_verify_passed();
    assert!(matches!(
        policy.can_poll_now("jedilus", t0 + 302_000),
        MessageBusDispatchDecision::Allowed { .. }
    ));

    // When: non-challenge 404 arrives -> permanently circuit-breaks for this session (survives verify/network change!)
    let u = policy.record_poll_outcome(MessageBusPollOutcome::UnsupportedEndpoint, t0 + 303_000);
    assert!(u.endpoint_unsupported);
    assert!(u.suspended);
    policy.on_verify_passed();
    policy.on_network_changed();
    assert_eq!(
        policy.can_poll_now("jedilus", t0 + 304_000),
        MessageBusDispatchDecision::Disabled {
            reason: "endpoint_unsupported"
        }
    );

    // When: session changes (new login / account switch) -> clears old key and unsupported flag cleanly
    policy.on_session_changed();
    assert!(policy.shared_session_key.is_none());
    assert!(!policy.endpoint_unsupported);
}

#[test]
fn bdd_message_bus_subdomain_urls_stay_strictly_classified_as_isolated_telemetry() {
    for url in [
        "https://linux.do/message-bus/cid123/poll",
        "https://ping.linux.do/message-bus/cid123/poll",
        "https://mb.idcflare.com/message-bus/cid123/poll",
        "https://bus.ldstatic.com/message-bus/cid123/poll",
    ] {
        assert!(
            is_telemetry_poll_url(url),
            "MessageBus poll URL must be classified as isolated telemetry: {url}"
        );
        assert!(
            is_passive_background_poll_url("POST", url),
            "MessageBus POST must be classified as passive background poll: {url}"
        );
    }
    assert!(!is_telemetry_poll_url("https://evil.com/message-bus/cid123/poll"));
    assert!(!is_telemetry_poll_url("https://linux.do/posts.json?q=/message-bus/"));
}

#[test]
fn bdd_message_bus_cross_origin_auth_rejected_re_enables_discovery_and_network_recovery_reports_suspension() {
    let mut policy = MessageBusPolicyState::default();
    let t0: i64 = 1_770_100_000_000;

    // Given: cross-origin MessageBus with an initially valid shared_session_key
    policy.mark_discovery_attempted(t0);
    policy.apply_discovered_config(
        Some("https://ping.linux.do"),
        Some("sk_initial"),
        "jedilus",
        t0,
    );
    assert!(
        !policy.can_attempt_discovery(t0 + 1_000),
        "Discovery must stay idle while endpoint + cross-origin key are both present"
    );

    // When: upstream rejects the cross-origin key (AuthRejected #1, recoverable)
    let auth1 = policy.record_poll_outcome(MessageBusPollOutcome::AuthRejected, t0 + 5_000);
    assert!(!auth1.suspended);
    assert!(
        policy.shared_session_key.is_none(),
        "AuthRejected must evict the stale shared_session_key"
    );
    assert!(
        policy.can_attempt_discovery(t0 + 6_000),
        "Clearing shared_session_key + resetting discovery throttle must immediately allow key re-discovery"
    );

    // When: re-discovery supplies a fresh shared_session_key -> polling resumes cleanly
    policy.apply_discovered_config(
        Some("https://ping.linux.do"),
        Some("sk_refreshed"),
        "jedilus",
        t0 + 70_000,
    );
    assert_eq!(
        policy.can_poll_now("jedilus", t0 + 70_000),
        MessageBusDispatchDecision::Allowed {
            base_url: "https://ping.linux.do".to_string(),
            cross_origin: true,
            shared_session_key: Some("sk_refreshed".to_string()),
        }
    );

    // When: 3 consecutive CF challenges suspend MessageBus, then the network route changes
    for i in 0..3 {
        policy.record_poll_outcome(
            MessageBusPollOutcome::ChallengeOrRateLimit { retry_after_ms: None },
            t0 + 80_000 + i * 1_000,
        );
    }
    assert!(policy.challenge_suspended);
    assert!(
        policy.on_network_changed(),
        "on_network_changed() must report true when clearing an active suspension so Core notifies clients"
    );
    assert!(!policy.challenge_suspended);
    assert!(
        !policy.on_network_changed(),
        "Repeated on_network_changed() when not suspended must report false"
    );
}

#[test]
fn bdd_notification_self_echo_suppressed_with_cursor_preserved_after_local_fetch_or_mark_read() {
    use serde_json::json;

    let mut policy = MessageBusPolicyState::default();
    let t0: i64 = 1_770_200_000_000;

    // Given: Logged-in user initiates `fetch_notifications_page` (first page, unread == 0)
    policy.note_local_notifications_activity(t0, true);

    // When: 290ms later (1 RTT, while `fetch_notifications_page` is still in flight),
    //       MessageBus receives `/notification/42` zero-unread state echo
    let mut batch = vec![
        json!({
            "channel": "/__status",
            "message_id": -1,
            "data": { "/notification/42": 105 }
        }),
        json!({
            "channel": "/notification/42",
            "message_id": 105,
            "data": {
                "unread_notifications": 0,
                "unread_high_priority_notifications": 0,
                "all_unread_notifications_count": 0,
                "unread_private_messages": 0,
                "new_personal_messages_notifications_count": 0,
                "last_notification": {
                    "notification": { "id": 8801, "read": true }
                },
                "recent": [[8801, true], [8800, true]]
            }
        }),
    ];
    policy.annotate_poll_messages(&mut batch, t0 + 290);
    policy.note_local_notifications_activity(t0 + 310, false);

    // Then: Core attaches `"lindoSuppressedEcho": true` on `/notification/42` AND preserves
    //       both messages and `message_id: 105` so client cursors advance without stalling!
    assert_eq!(batch.len(), 2);
    assert!(batch[0].get("lindoSuppressedEcho").is_none());
    assert_eq!(batch[1]["channel"], "/notification/42");
    assert_eq!(batch[1]["message_id"], 105);
    assert_eq!(batch[1]["lindoSuppressedEcho"], json!(true));

    // And When: 15s later (outside the 6s activity window) an identical zero-unread fingerprint arrives
    // Then: Rule A's observed zero-unread fingerprint match still suppresses redundant zero-unread echoes
    let mut delayed_echo = vec![json!({
        "channel": "/notification/42",
        "message_id": 106,
        "data": {
            "unread_notifications": 0,
            "unread_high_priority_notifications": 0,
            "all_unread_notifications_count": 0,
            "unread_private_messages": 0,
            "new_personal_messages_notifications_count": 0,
            "last_notification": {
                "notification": { "id": 8801, "read": true }
            },
            "recent": [[8801, true], [8800, true]]
        }
    })];
    policy.annotate_poll_messages(&mut delayed_echo, t0 + 15_000);
    assert_eq!(delayed_echo[0]["message_id"], 106);
    assert_eq!(delayed_echo[0]["lindoSuppressedEcho"], json!(true));
}

#[test]
fn bdd_notification_push_stays_actionable_on_unread_delta_new_id_and_read_elsewhere_while_deduping_6s_frames() {
    use lindo_core::net::message_bus_policy::NotificationPushAction;
    use serde_json::json;

    let mut policy = MessageBusPolicyState::default();
    let t0: i64 = 1_770_300_000_000;

    // Given: Initial zero-unread self-echo was suppressed after local fetch
    policy.note_local_notifications_activity(t0, false);
    assert_eq!(
        policy.classify_notification_push_for_channel(
            "/notification/42",
            &json!({
                "unread_notifications": 0,
                "all_unread_notifications_count": 0,
                "last_notification": { "notification": { "id": 9001, "read": true } },
                "recent": [[9001, true]]
            }),
            t0 + 250,
        ),
        NotificationPushAction::SuppressSelfEcho
    );

    // 1. When: New unread notification arrives (`0 -> 1`, id 9002) even 500ms later
    //    Then: Immediately `Actionable` (never suppressed!)
    let unread_one = json!({
        "unread_notifications": 1,
        "all_unread_notifications_count": 1,
        "last_notification": { "notification": { "id": 9002, "read": false } },
        "recent": [[9002, false], [9001, true]]
    });
    let mut batch_new = vec![json!({
        "channel": "/notification/42",
        "message_id": 201,
        "data": unread_one.clone(),
        "lindoSuppressedEcho": true // Even a spoofed incoming flag is stripped when Actionable
    })];
    policy.annotate_poll_messages(&mut batch_new, t0 + 800);
    assert_eq!(batch_new[0]["message_id"], 201);
    assert!(batch_new[0].get("lindoSuppressedEcho").is_none());

    // 2. When: Pure duplicate of that exact `unread=1, id=9002` frame arrives within 6,000ms (Rule B)
    //    Then: Suppressed as duplicate frame
    assert_eq!(
        policy.classify_notification_push_for_channel("/notification/42", &unread_one, t0 + 2_000),
        NotificationPushAction::SuppressSelfEcho
    );

    // 3. When: `1 -> 1` replacement arrives (still `unread=1`, but new `last_notification.id = 9003`!)
    //    Then: Immediately `Actionable`!
    assert_eq!(
        policy.classify_notification_push_for_channel(
            "/notification/42",
            &json!({
                "unread_notifications": 1,
                "all_unread_notifications_count": 1,
                "last_notification": { "notification": { "id": 9003, "read": false } },
                "recent": [[9003, false], [9002, true]]
            }),
            t0 + 2_500,
        ),
        NotificationPushAction::Actionable
    );

    // 4. When: Notification is read on ANOTHER device (`1 -> 0` read-elsewhere, no local mark_read!)
    //    Then: Immediately `Actionable` so Lindo clears its unread badge!
    assert_eq!(
        policy.classify_notification_push_for_channel(
            "/notification/42",
            &json!({
                "unread_notifications": 0,
                "all_unread_notifications_count": 0,
                "last_notification": { "notification": { "id": 9003, "read": true } },
                "recent": [[9003, true], [9002, true]]
            }),
            t0 + 3_200,
        ),
        NotificationPushAction::Actionable
    );

    // 5. When: Zero-unread push carries a brand-new `last_notification.id = 9004`
    //    Then: Immediately `Actionable`!
    assert_eq!(
        policy.classify_notification_push_for_channel(
            "/notification/42",
            &json!({
                "unread_notifications": 0,
                "all_unread_notifications_count": 0,
                "last_notification": { "notification": { "id": 9004, "read": true } },
                "recent": [[9004, true], [9003, true]]
            }),
            t0 + 4_000,
        ),
        NotificationPushAction::Actionable
    );
}

#[test]
fn bdd_notification_unknown_payload_fails_open_outside_debounce_and_session_change_clears_echo_state() {
    use lindo_core::net::message_bus_policy::{
        MessageBusPolicyState, NotificationPushAction, MESSAGE_BUS_NOTIFICATION_ECHO_WINDOW_MS,
    };
    use serde_json::json;

    let mut policy = MessageBusPolicyState::default();
    let t0: i64 = 1_770_400_000_000;

    // Contract 3 — Unknown / schema-changed / missing-fields payload:
    // Even immediately after local notification activity, an unknown payload MUST Fail-Open first!
    policy.note_local_notifications_activity(t0, false);
    let unknown_empty = json!({});
    assert_eq!(
        policy.classify_notification_push_for_channel("/notification/42", &unknown_empty, t0 + 100),
        NotificationPushAction::Actionable
    );
    // Repeated identical empty/unknown packet within 6,000ms debounce window is suppressed (no 1.5s loop)
    assert_eq!(
        policy.classify_notification_push_for_channel("/notification/42", &unknown_empty, t0 + 1_600),
        NotificationPushAction::SuppressSelfEcho
    );
    assert_eq!(
        policy.classify_notification_push_for_channel("/notification/42", &unknown_empty, t0 + 4_500),
        NotificationPushAction::SuppressSelfEcho
    );
    // Once outside the 6,000ms debounce window, Fail-Open lets it through again!
    assert_eq!(
        policy.classify_notification_push_for_channel(
            "/notification/42",
            &unknown_empty,
            t0 + 100 + MESSAGE_BUS_NOTIFICATION_ECHO_WINDOW_MS + 10,
        ),
        NotificationPushAction::Actionable
    );

    // Contract 4 — Account switch / logout (`on_session_changed()`):
    // Given: Account A (`uid=42`) had recent local fetch activity & an observed zero-unread fingerprint
    policy.note_local_notifications_activity(t0 + 20_000, false);
    let zero_payload = json!({
        "unread_notifications": 0,
        "all_unread_notifications_count": 0,
        "last_notification": { "notification": { "id": 7777, "read": true } },
        "recent": [[7777, true]]
    });
    assert_eq!(
        policy.classify_notification_push_for_channel("/notification/42", &zero_payload, t0 + 20_200),
        NotificationPushAction::SuppressSelfEcho
    );

    // When: User logs out / switches to Account B (`on_session_changed()`)
    policy.on_session_changed();

    // Then: Old account fingerprints & local timestamps are completely wiped — Account B's first
    //       `/notification/99` event (and even re-logging into `/notification/42`) is Actionable!
    assert_eq!(
        policy.classify_notification_push_for_channel("/notification/99", &zero_payload, t0 + 20_500),
        NotificationPushAction::Actionable
    );
}

#[test]
fn bdd_transient_discovery_failure_recovers_in_25s_without_30m_lockout_and_respects_cf_backoff() {
    use lindo_core::net::message_bus_policy::{
        MessageBusPolicyState, MESSAGE_BUS_DISCOVERY_CHALLENGE_COOLDOWN_MS,
        MESSAGE_BUS_DISCOVERY_RETRY_COOLDOWN_MS,
    };

    let mut policy = MessageBusPolicyState::default();
    let t0: i64 = 1_770_500_000_000;

    // Given: Cold start on synthetic bridge (`/about` discovery has not yet resolved an endpoint)
    assert!(policy.can_attempt_discovery(t0));
    policy.mark_discovery_attempted(t0);
    assert!(!policy.can_attempt_discovery(t0 + 5_000));

    // When: Initial `/about` HTML discovery times out transiently (no CF challenge)
    policy.note_discovery_incomplete(false, t0 + 8_000);

    // Then: Discovery retries calmly with escalating steps (25s -> 60s -> 180s -> 30m)
    assert!(!policy.can_attempt_discovery(t0 + 8_000 + MESSAGE_BUS_DISCOVERY_RETRY_COOLDOWN_MS - 1));
    assert!(policy.can_attempt_discovery(t0 + 8_000 + MESSAGE_BUS_DISCOVERY_RETRY_COOLDOWN_MS));
    policy.note_discovery_incomplete(false, t0 + 40_000);
    assert!(!policy.can_attempt_discovery(t0 + 40_000 + 59_999));
    assert!(policy.can_attempt_discovery(t0 + 40_000 + 60_000));

    // When: Discovery encounters a Cloudflare challenge on `/about`
    policy.mark_discovery_attempted(t0 + 40_000);
    policy.note_discovery_incomplete(true, t0 + 41_000);

    // Then: Backs off for 120s (never storming CF), suspends after 3 CF hits, and `on_verify_passed()` unlocks immediately
    assert!(!policy.can_attempt_discovery(t0 + 41_000 + 30_000));
    assert!(policy.can_attempt_discovery(t0 + 41_000 + MESSAGE_BUS_DISCOVERY_CHALLENGE_COOLDOWN_MS));
    policy.mark_discovery_attempted(t0 + 200_000);
    policy.note_discovery_incomplete(true, t0 + 201_000);
    policy.mark_discovery_attempted(t0 + 350_000);
    policy.note_discovery_incomplete(true, t0 + 351_000);
    assert!(policy.challenge_suspended, "3rd discovery CF challenge must suspend until verify passes");
    assert!(!policy.can_attempt_discovery(t0 + 600_000));
    policy.on_verify_passed();
    assert!(!policy.challenge_suspended);
    assert!(policy.can_attempt_discovery(t0 + 600_500));
}
