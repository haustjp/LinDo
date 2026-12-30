use lindo_core::domains::screentrack::verification_block_delay_ms_for_streak;
use lindo_core::unified_net_guard::dispatch_sync_command;
use serde_json::json;

#[test]
fn bdd_screentrack_isolates_timings_challenges_retires_nagging_pill_and_enforces_network_scoped_snoozes() {
    let scope = "bdd_screentrack_scope";
    dispatch_sync_command(
        "ug_net_reset_for_testing",
        &json!({ "scope": scope, "nowMs": 1_000 }),
    );

    // Given: `POST /topics/timings` hits 3 consecutive confirmed remote CF 403 challenges on `wifi_home`
    // 1st and 2nd stay quiet; 3rd surfaces the restrained user-initiated manual verify hint (`triggered=true`)
    // without touching foreground verify attention or global background rate-limit gates.
    for i in 0..3 {
        let res = dispatch_sync_command(
            "ug_net_note_reading_sync_challenge",
            &json!({
                "scope": scope,
                "carriedCf": "cf_stale_1",
                "netSig": "wifi_home",
                "nowMs": 1_000
            }),
        )
        .unwrap();
        assert_eq!(res["triggered"], i == 2);
    }

    let net_status = dispatch_sync_command(
        "ug_net_query_status",
        &json!({ "scope": scope, "nowMs": 1_000 }),
    )
    .unwrap();
    assert_eq!(net_status["readingSyncVerifyNeeded"], true);
    assert_eq!(net_status["hasUnresolvedTimingsChallenge"], true);
    assert_eq!(net_status["verifyAttentionNeeded"], false);
    assert_eq!(net_status["shouldBlockBackgroundForRateLimit"], false);

    // Dismissing on `wifi_home` clears the pill and arms a 30m route-scoped snooze
    dispatch_sync_command(
        "ug_net_dismiss_reading_sync_hint",
        &json!({
            "scope": scope,
            "carriedCf": "cf_stale_1",
            "netSig": "wifi_home",
            "nowMs": 2_000
        }),
    );
    for _ in 0..3 {
        let res = dispatch_sync_command(
            "ug_net_note_reading_sync_challenge",
            &json!({
                "scope": scope,
                "carriedCf": null,
                "netSig": "wifi_home",
                "nowMs": 60_000
            }),
        )
        .unwrap();
        assert_eq!(res["triggered"], false);
    }

    dispatch_sync_command(
        "ug_net_arm_reading_sync_force_verify",
        &json!({ "scope": scope }),
    );
    assert_eq!(
        dispatch_sync_command(
            "ug_net_consume_reading_sync_force_verify",
            &json!({ "scope": scope })
        ),
        Some(json!(true))
    );
    dispatch_sync_command(
        "ug_net_on_verify_finished_without_pass",
        &json!({ "scope": scope, "netSig": "cell_5g", "nowMs": 70_000 }),
    );
    for _ in 0..3 {
        let res = dispatch_sync_command(
            "ug_net_note_reading_sync_challenge",
            &json!({
                "scope": scope,
                "carriedCf": null,
                "netSig": "cell_5g",
                "nowMs": 100_000
            }),
        )
        .unwrap();
        assert_eq!(res["triggered"], false);
    }

    // Network change resets both snooze AND active timing backoff while preserving health counters
    dispatch_sync_command(
        "ug_net_record_timings_outcome",
        &json!({ "scope": scope, "kind": "ok", "status": 200, "nowMs": 110_000 }),
    );
    dispatch_sync_command(
        "ug_net_record_timings_outcome",
        &json!({ "scope": scope, "kind": "netErr", "status": 0, "code": "timeout", "nowMs": 112_000 }),
    );
    dispatch_sync_command(
        "ug_net_record_timings_outcome",
        &json!({ "scope": scope, "kind": "backoffSkip", "nowMs": 113_000 }),
    );
    dispatch_sync_command(
        "ug_net_defer_reading_timings",
        &json!({ "scope": scope, "sessionGen": 42, "nowMs": 115_000 }),
    );
    dispatch_sync_command(
        "ug_net_reset_on_network_change",
        &json!({ "scope": scope, "nowMs": 120_000 }),
    );
    assert_eq!(
        dispatch_sync_command(
            "ug_net_reading_timings_remaining_ms",
            &json!({ "scope": scope, "sessionGen": 42, "nowMs": 121_000 })
        ),
        Some(json!(0)),
        "NetworkChanged must clear stale timing backoff for the new route"
    );
    let post_net_status = dispatch_sync_command(
        "ug_net_reading_sync_status",
        &json!({ "scope": scope, "nowMs": 125_000 }),
    )
    .unwrap();
    let diag = post_net_status["timingsSyncDiag"].as_str().unwrap_or("");
    assert!(diag.contains("ok=1"), "diag={diag}");
    assert!(diag.contains("netErr=1"), "diag={diag}");
    assert!(diag.contains("backoffSkip=1"), "diag={diag}");

    // Timing backoff & queue retry streak delays stay deterministic
    assert_eq!(verification_block_delay_ms_for_streak(1), 90_000);
    assert_eq!(verification_block_delay_ms_for_streak(3), 90_000);
    assert_eq!(verification_block_delay_ms_for_streak(4), 180_000);
    assert_eq!(verification_block_delay_ms_for_streak(6), 600_000);

    // Invariant (P1-3): an active `ReadingTimingBackoff` survives `note_timings_healthy` and
    // `reset_reading_sync_challenge_state` until explicitly reset or expired.
    let defer_ms = dispatch_sync_command(
        "ug_net_defer_reading_timings",
        &json!({ "scope": scope, "sessionGen": 42, "nowMs": 200_000 }),
    )
    .unwrap();
    assert_eq!(defer_ms, json!(120_000));

    dispatch_sync_command("ug_net_note_reading_sync_healthy", &json!({ "scope": scope }));
    dispatch_sync_command(
        "ug_net_reset_reading_sync_challenge",
        &json!({ "scope": scope, "clearDismiss": true }),
    );
    assert_eq!(
        dispatch_sync_command(
            "ug_net_reading_timings_remaining_ms",
            &json!({ "scope": scope, "sessionGen": 42, "nowMs": 205_000 })
        ),
        Some(json!(115_000))
    );
}

#[test]
fn bdd_bridge_engine_screentrack_dismiss_unresolved_and_force_refresh_contracts() {
    use lindo_core::bridge::BridgeEngine;
    use lindo_core::legacy::PersistedState;

    // Given: BridgeEngine starts with a persisted cf_clearance and arms reading-sync force verify
    let engine = BridgeEngine::new(PersistedState {
        raw_cookies: "_t=tok; cf_clearance=cf_poisoned_1".into(),
        ..Default::default()
    });

    // When: arm_reading_sync_force_verify -> consumed once on next manual verify
    engine.arm_reading_sync_force_verify();
    assert!(engine.consume_reading_sync_force_verify());
    assert!(!engine.consume_reading_sync_force_verify());

    // When: dismiss_reading_sync_verify_hint is invoked with carriedCf (matching Android/Harmony FFI)
    engine.dismiss_reading_sync_verify_hint(None, Some("cf_poisoned_1"));
    let st = engine.reading_sync_status_json();
    assert_eq!(st["verifyNeeded"], false);
    assert!(st["snoozedUntilMs"].as_i64().unwrap_or(0) > 0);

    // When: manual verification finishes without passing after arming force verify
    engine.reset_reading_sync_challenge(None, true);
    engine.arm_reading_sync_force_verify();
    engine.note_reading_sync_verify_finished_without_pass(None);
    let st_after = engine.reading_sync_status_json();
    assert_eq!(st_after["verifyNeeded"], false);
    assert!(st_after["snoozedUntilMs"].as_i64().unwrap_or(0) > 0);

    // When: session switches to a different user, residual screentrack & snooze state is cleared symmetrically
    engine.arm_reading_sync_force_verify();
    engine.sync_host_session_auth(lindo_core::bridge::HostSessionAuthSync {
        scope: Some("bdd_engine_switch_scope".into()),
        username: Some("alice".into()),
        is_logged_in: true,
        raw_cookies: Some("_t=tok_alice".into()),
        ..Default::default()
    });
    let st_switched = engine.reading_sync_status_json();
    assert_eq!(st_switched["verifyNeeded"], false);
    assert_eq!(st_switched["forceRefreshArmed"], false);
    assert_eq!(st_switched["hasUnresolved"], false);
    assert_eq!(st_switched["snoozedUntilMs"], 0);
}

#[test]
fn bdd_screentrack_snooze_suppresses_silent_refresh_and_invalidates_on_network_switch() {
    use lindo_core::domains::screentrack::ScreenTrackStateMachine;

    let mut sm = ScreenTrackStateMachine::default();
    // Given: 3 confirmed remote CF 403 challenges surface the manual verify hint on the 3rd hit
    assert!(!sm.note_timings_hard_challenge(None, "wifi_a", 1_000));
    assert!(!sm.note_timings_hard_challenge(None, "wifi_a", 2_000));
    assert!(sm.note_timings_hard_challenge(None, "wifi_a", 3_000));
    assert!(sm.reading_sync_verify_needed);

    // When: user dismisses hint on `wifi_a`
    sm.dismiss_verify_hint(None, "wifi_a", 4_000);
    assert!(!sm.reading_sync_verify_needed);
    assert_eq!(sm.reading_sync_snoozed_net_sig, "wifi_a");
    assert!(sm.reading_sync_snoozed_until_ms > 4_000);

    // When: user explicitly arms & exits verification without passing on `wifi_b`
    sm.arm_force_verify();
    sm.on_verification_finished_without_pass("wifi_b", 20_000);
    assert_eq!(sm.reading_sync_snoozed_net_sig, "wifi_b");
    assert!(sm.unresolved_verify_snooze_active);
    // Switching to `cell_5g` clears the route-scoped snooze and restarts streak at 1 (no immediate pill on 1st hit)
    assert!(!sm.note_timings_hard_challenge(Some("cf_new_on_same_net"), "cell_5g", 33_000));
    assert!(!sm.reading_sync_verify_needed);
    assert!(!sm.unresolved_verify_snooze_active);
    // 2nd & 3rd confirmed CF 403 on `cell_5g` surface the manual verify hint again
    assert!(!sm.note_timings_hard_challenge(Some("cf_new_on_same_net"), "cell_5g", 34_000));
    assert!(sm.note_timings_hard_challenge(Some("cf_new_on_same_net"), "cell_5g", 35_000));
    assert!(sm.reading_sync_verify_needed);
    // Network switch cleanly dismisses stale pill & resets timing backoff while preserving health stats
    sm.health.record_ok(36_000);
    assert!(sm.on_network_changed());
    assert!(!sm.reading_sync_verify_needed);
    assert_eq!(sm.health.ok_count, 1);

    // FFI exposure for canonical streak delay & isolated timing backoff handle lifecycle
    assert_eq!(
        dispatch_sync_command("ug_screentrack_verification_block_delay_ms", &json!({ "streak": 4 })),
        Some(json!(180_000))
    );
    let h = dispatch_sync_command("ug_timing_backoff_create", &json!({}))
        .unwrap()
        .as_u64()
        .unwrap();
    assert_eq!(
        dispatch_sync_command("ug_timing_backoff_record", &json!({ "handle": h, "account": 7, "nowMs": 10_000 })),
        Some(json!(120_000))
    );
    assert_eq!(
        dispatch_sync_command("ug_timing_backoff_remaining", &json!({ "handle": h, "account": 7, "nowMs": 20_000 })),
        Some(json!(110_000))
    );
    assert_eq!(
        dispatch_sync_command("ug_timing_backoff_destroy", &json!({ "handle": h })),
        Some(json!(true))
    );
    assert_eq!(
        dispatch_sync_command("ug_timing_backoff_destroy", &json!({ "handle": h })),
        Some(json!(false))
    );
}

#[test]
fn bdd_timing_backoff_clock_domain_is_consistent_across_bridge_and_ffi_and_clamped_on_skew() {
    use lindo_core::domains::screentrack::ReadingTimingBackoffDomain;

    // 1. Backward wall-clock / NTP skew never traps timings in multi-year cooldown and is bounded <= 300s
    let mut dom = ReadingTimingBackoffDomain::default();
    let epoch_ms: i64 = 1_770_000_000_000;
    assert_eq!(dom.record(42, epoch_ms), 120_000);
    assert_eq!(dom.remaining(42, epoch_ms + 10_000), 110_000);
    // Relative/skewed timestamp earlier than last_hit_at_ms must return 0 (never ~56 years!)
    assert_eq!(dom.remaining(42, 5_000), 0);

    // 2. Shared canonical FFI `ug_net_defer_reading_timings` + `BridgeEngine::new_for_app` share epoch-ms domain
    let _ = dispatch_sync_command("ug_net_reset_reading_timings", &json!({ "scope": "android" }));
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let deferred = dispatch_sync_command(
        "ug_net_defer_reading_timings",
        &json!({ "scope": "android", "account": 99, "nowMs": now_ms }),
    )
    .unwrap()
    .as_i64()
    .unwrap();
    assert_eq!(deferred, 120_000);
    let rem = dispatch_sync_command(
        "ug_net_reading_timings_remaining_ms",
        &json!({ "scope": "android", "account": 99, "nowMs": now_ms + 5_000 }),
    )
    .unwrap()
    .as_i64()
    .unwrap();
    assert_eq!(rem, 115_000);

    // Reset via BridgeEngine::new_for_app clears shared canonical state cleanly
    let eng = lindo_core::bridge::BridgeEngine::new_for_app(Default::default());
    eng.reset_reading_timings_backoff();
    let after_reset = dispatch_sync_command(
        "ug_net_reading_timings_remaining_ms",
        &json!({ "scope": "android", "account": 99, "nowMs": now_ms + 5_000 }),
    )
    .unwrap()
    .as_i64()
    .unwrap();
    assert_eq!(after_reset, 0);
}
