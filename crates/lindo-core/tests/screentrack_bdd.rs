use lindo_core::domains::screentrack::verification_block_delay_ms_for_streak;
use lindo_core::unified_net_guard::dispatch_sync_command;
use serde_json::json;

#[test]
fn bdd_screentrack_isolates_timings_challenges_and_enforces_network_scoped_snoozes() {
    let scope = "bdd_screentrack_scope";
    dispatch_sync_command(
        "ug_net_reset_for_testing",
        &json!({ "scope": scope, "nowMs": 1_000 }),
    );

    // Given: `POST /topics/timings` hits 3 consecutive hard challenges on `wifi_home`
    for expected_trigger in [false, false, true] {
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
        assert_eq!(res["triggered"], expected_trigger);
    }

    // Then: only non-intrusive `readingSyncVerifyNeeded` lights up; foreground `verifyAttentionNeeded` stays false
    let net_status = dispatch_sync_command(
        "ug_net_query_status",
        &json!({ "scope": scope, "nowMs": 1_000 }),
    )
    .unwrap();
    assert_eq!(net_status["readingSyncVerifyNeeded"], true);
    assert_eq!(net_status["hasUnresolvedTimingsChallenge"], true);
    assert_eq!(net_status["verifyAttentionNeeded"], false);
    assert_eq!(net_status["shouldBlockBackgroundForRateLimit"], false);

    // When: user dismisses hint on `wifi_home`, even if `cf_clearance` is cleared to null, 30m snooze suppresses repeats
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

    // When: user switches network (`wifi_home` -> `cell_5g`), snooze invalidates and 3 hits re-notify
    for expected_trigger in [false, false, true] {
        let res = dispatch_sync_command(
            "ug_net_note_reading_sync_challenge",
            &json!({
                "scope": scope,
                "carriedCf": null,
                "netSig": "cell_5g",
                "nowMs": 65_000
            }),
        )
        .unwrap();
        assert_eq!(res["triggered"], expected_trigger);
    }

    // When: user taps verify (`arm`) and closes modal without passing, 15m unresolved snooze prevents nagging loop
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
    assert_eq!(st["readingSyncVerifyNeeded"], false);
    assert!(st["snoozedUntilMs"].as_i64().unwrap_or(0) > 0);

    // When: manual verification finishes without passing after arming force verify
    engine.reset_reading_sync_challenge(None, true);
    engine.arm_reading_sync_force_verify();
    engine.note_reading_sync_verify_finished_without_pass(None);
    let st_after = engine.reading_sync_status_json();
    assert_eq!(st_after["readingSyncVerifyNeeded"], false);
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
    assert_eq!(st_switched["readingSyncVerifyNeeded"], false);
    assert_eq!(st_switched["forceRefreshArmed"], false);
    assert_eq!(st_switched["hasUnresolved"], false);
    assert_eq!(st_switched["snoozedUntilMs"], 0);
}

#[test]
fn bdd_screentrack_snooze_not_bypassed_by_cookie_after_unresolved_or_none_dismiss() {
    use lindo_core::domains::screentrack::ScreenTrackStateMachine;

    let mut sm = ScreenTrackStateMachine::default();
    // Given: 3 hard challenges with no cf_clearance trigger hint on wifi_a
    assert!(!sm.note_timings_hard_challenge(None, "wifi_a", 1_000));
    assert!(!sm.note_timings_hard_challenge(None, "wifi_a", 2_000));
    assert!(sm.note_timings_hard_challenge(None, "wifi_a", 3_000));

    // When: user dismisses hint with no cookie; later requests on SAME network carry cf_a
    sm.dismiss_verify_hint(None, "wifi_a", 4_000);
    for t in [10_000, 11_000, 12_000] {
        assert!(!sm.note_timings_hard_challenge(Some("cf_a"), "wifi_a", t));
    }

    // When: user explicitly arms & exits verification without passing on wifi_b
    sm.arm_force_verify();
    sm.on_verification_finished_without_pass("wifi_b", 20_000);
    // Then: even a non-empty cf_clearance on SAME network stays snoozed for 15 minutes
    for t in [30_000, 31_000, 32_000] {
        assert!(!sm.note_timings_hard_challenge(Some("cf_new_on_same_net"), "wifi_b", t));
    }
    // Switching networks invalidates snooze and allows re-trigger after 3 hits
    assert!(!sm.note_timings_hard_challenge(Some("cf_new_on_same_net"), "cell_5g", 33_000));
    assert!(!sm.note_timings_hard_challenge(Some("cf_new_on_same_net"), "cell_5g", 34_000));
    assert!(sm.note_timings_hard_challenge(Some("cf_new_on_same_net"), "cell_5g", 35_000));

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

#[test]
fn bdd_screentrack_silent_refresh_enforces_route_scoped_15m_cooldown_and_single_flight_and_respects_snooze() {
    use lindo_core::domains::screentrack::{
        ScreenTrackStateMachine, READING_SYNC_SILENT_REFRESH_COOLDOWN_MS,
    };

    let mut sm = ScreenTrackStateMachine::default();
    let t0: i64 = 1_770_000_000_000;

    // Given: user is typing or foreground busy (`can_run_now = false`)
    // Then: silent refresh MUST NOT run and MUST NOT stamp a cooldown
    assert!(!sm.try_claim_silent_refresh("wifi_home", t0, false));
    assert!(!sm.silent_refresh_in_flight);
    assert_eq!(sm.last_silent_refresh_at_ms, 0);

    // Given: `POST /topics/timings` hits Hit #1 hard CF 403 while idle (`can_run_now = true`)
    // When: silent refresh claims the single-flight slot
    assert!(!sm.note_timings_hard_challenge(Some("cf_old"), "wifi_home", t0));
    assert!(sm.try_claim_silent_refresh("wifi_home", t0, true));
    assert!(sm.silent_refresh_in_flight);

    // Then: a concurrent 2nd attempt MUST be rejected (strict single-flight)
    assert!(!sm.try_claim_silent_refresh("wifi_home", t0 + 1_000, true));

    // When: silent attempt finishes without passing (interactive Turnstile needed)
    sm.finish_silent_refresh(false);
    assert!(!sm.silent_refresh_in_flight);

    // Then: subsequent hits on the SAME route within 15 minutes MUST be suppressed by cooldown
    assert!(!sm.try_claim_silent_refresh(
        "wifi_home",
        t0 + READING_SYNC_SILENT_REFRESH_COOLDOWN_MS - 1_000,
        true
    ));

    // When: network route switches (`wifi_home` -> `cell_5g`)
    // Then: the new route gets 1 fresh silent attempt immediately
    assert!(sm.try_claim_silent_refresh("cell_5g", t0 + 60_000, true));
    sm.finish_silent_refresh(true);
    assert!(!sm.silent_refresh_in_flight);
    assert!(!sm.reading_sync_verify_needed);
    assert_eq!(sm.consecutive_timings_hard_challenges, 0);
    assert!(!sm.has_unresolved_timings_challenge);

    // Even after success, immediate re-challenge on the SAME route respects the 15-min anti-loop cooldown
    assert!(!sm.try_claim_silent_refresh("cell_5g", t0 + 70_000, true));

    // Once 15 minutes elapse on `cell_5g`, silent refresh is eligible again unless snoozed
    let t_later = t0 + 60_000 + READING_SYNC_SILENT_REFRESH_COOLDOWN_MS + 1;
    sm.dismiss_verify_hint(Some("cf_new"), "cell_5g", t_later);
    assert!(
        !sm.try_claim_silent_refresh("cell_5g", t_later + 10_000, true),
        "Active user-dismiss snooze on current route must suppress silent refresh"
    );
    // Route change clears snooze and allows silent refresh
    assert!(sm.try_claim_silent_refresh("wifi_office", t_later + 10_000, true));
    sm.finish_silent_refresh(false);
}

#[test]
fn bdd_screentrack_pending_silent_refresh_arms_when_busy_and_runs_once_idle_even_after_hit3() {
    use lindo_core::domains::screentrack::ScreenTrackStateMachine;

    let mut sm = ScreenTrackStateMachine::default();
    let t0: i64 = 1_770_200_000_000;

    // Given: foreground is busy (`can_run_now = false`) while Hits 1..3 of POST /topics/timings hit CF 403
    assert!(!sm.note_timings_hard_challenge(None, "cell_5g", t0));
    assert!(!sm.try_claim_silent_refresh("cell_5g", t0, false));
    assert!(
        sm.pending_silent_refresh,
        "Busy foreground during timings challenge must arm deferred silent refresh instead of dropping it"
    );
    assert_eq!(sm.last_silent_refresh_at_ms, 0);

    assert!(!sm.note_timings_hard_challenge(None, "cell_5g", t0 + 1_000));
    assert!(!sm.try_claim_silent_refresh("cell_5g", t0 + 1_000, false));

    // Hit #3 lights the pill, yet route cooldown hasn't been spent so pending silent refresh stays armed
    assert!(sm.note_timings_hard_challenge(None, "cell_5g", t0 + 2_000));
    assert!(sm.reading_sync_verify_needed);
    assert!(!sm.try_claim_silent_refresh("cell_5g", t0 + 2_000, false));
    assert!(sm.pending_silent_refresh);

    // When: foreground finishes (`can_run_now = true`)
    // Then: deferred silent refresh claims the slot even though Hit 3 lit the pill
    assert!(
        sm.try_claim_silent_refresh("cell_5g", t0 + 2_500, true),
        "Deferred silent refresh must execute once foreground drains even if Hit 3 already lit the pill"
    );
    assert!(!sm.pending_silent_refresh);
    assert!(sm.silent_refresh_in_flight);

    // When: silent /challenge succeeds -> pill and consecutive counters clear atomically
    sm.finish_silent_refresh(true);
    assert!(!sm.silent_refresh_in_flight);
    assert!(!sm.reading_sync_verify_needed);
    assert_eq!(sm.consecutive_timings_hard_challenges, 0);

    // Contrast: user dismiss clears any armed pending_silent_refresh
    assert!(!sm.note_timings_hard_challenge(None, "wifi_work", t0 + 50_000));
    assert!(!sm.try_claim_silent_refresh("wifi_work", t0 + 50_000, false));
    assert!(sm.pending_silent_refresh);
    sm.dismiss_verify_hint(None, "wifi_work", t0 + 51_000);
    assert!(!sm.pending_silent_refresh);
}

#[test]
fn bdd_screentrack_preemption_does_not_burn_15m_cooldown_and_defers_pill_until_silent_exhausted() {
    use lindo_core::domains::screentrack::{
        ScreenTrackStateMachine, SilentRefreshOutcome, READING_SYNC_MAX_PREEMPT_RETRIES,
        READING_SYNC_SILENT_PREEMPT_BACKOFF_MS, READING_SYNC_SILENT_REFRESH_COOLDOWN_MS,
    };

    let mut sm = ScreenTrackStateMachine::default();
    let t0: i64 = 1_798_359_012_160;

    // Given: Samsung SM-S9380 hits POST /topics/timings CF 403 (`cf#68a061`) on `ech_wifi`
    // and starts silent `/challenge` refresh
    assert!(
        !sm.note_timings_hard_challenge_with_silent_capability(
            Some("cf_68a061"),
            "ech_wifi",
            t0,
            true
        )
    );
    assert!(sm.try_claim_silent_refresh("ech_wifi", t0, true));

    // When: 4.64s later user taps "热门", preempting the in-flight silent `/challenge`
    let t_preempt = t0 + 4_704;
    let emit_pill =
        sm.finish_silent_refresh_with_outcome(SilentRefreshOutcome::Preempted, "ech_wifi", t_preempt);
    assert!(!emit_pill, "Foreground preemption must never pop the verify pill");
    assert!(!sm.reading_sync_verify_needed);
    assert!(
        sm.pending_silent_refresh,
        "Preemption must re-arm pending_silent_refresh for the next quiet reading window"
    );
    assert_eq!(
        sm.last_silent_refresh_at_ms, 0,
        "Preemption MUST NOT stamp the 15-minute cooldown"
    );
    assert!(sm.is_silent_refresh_viable("ech_wifi", t_preempt + 1_000));

    // Even if Hits #2 and #3 arrive while silent auto-pass is still viable, pill stays suppressed!
    assert!(
        !sm.note_timings_hard_challenge_with_silent_capability(
            Some("cf_68a061"),
            "ech_wifi",
            t_preempt + 1_500,
            true
        )
    );
    assert!(
        !sm.note_timings_hard_challenge_with_silent_capability(
            Some("cf_68a061"),
            "ech_wifi",
            t_preempt + 2_500,
            true
        ),
        "Hit #3 must not prematurely flash the manual verify pill while silent auto-pass is still viable"
    );
    assert!(!sm.reading_sync_verify_needed);

    // Within the short preempt backoff (< 4.5s), slot waits cleanly
    assert!(!sm.try_claim_silent_refresh("ech_wifi", t_preempt + 2_000, true));
    assert!(sm.pending_silent_refresh);

    // When: user enters the quiet reading window (`16:10:31`) past preempt backoff
    let t_quiet = t_preempt + READING_SYNC_SILENT_PREEMPT_BACKOFF_MS + 500;
    assert!(
        sm.try_claim_silent_refresh("ech_wifi", t_quiet, true),
        "Quiet reading window after preemption must immediately claim silent refresh"
    );
    assert!(
        !sm.finish_silent_refresh_with_outcome(
            SilentRefreshOutcome::Succeeded,
            "ech_wifi",
            t_quiet + 10_380
        )
    );
    assert!(!sm.reading_sync_verify_needed);
    assert!(!sm.has_unresolved_timings_challenge);
    assert_eq!(sm.consecutive_timings_hard_challenges, 0);
    // After success, anti-loop 15m stamp IS active on `ech_wifi`
    assert!(!sm.try_claim_silent_refresh("ech_wifi", t_quiet + 20_000, true));

    // Scenario B: On another route `cell_interactive`, 3 challenges accumulate while silent is viable,
    // then silent `/challenge` hits an interactive Turnstile checkbox (`Exhausted`) -> pill lights up!
    let mut sm_interactive = ScreenTrackStateMachine::default();
    for step in 0..3 {
        assert!(
            !sm_interactive.note_timings_hard_challenge_with_silent_capability(
                Some("cf_stale"),
                "cell_interactive",
                t0 + step * 1_000,
                true
            )
        );
    }
    assert!(!sm_interactive.reading_sync_verify_needed);
    assert!(sm_interactive.try_claim_silent_refresh("cell_interactive", t0 + 4_000, true));
    assert!(
        sm_interactive.finish_silent_refresh_with_outcome(
            SilentRefreshOutcome::Exhausted,
            "cell_interactive",
            t0 + 5_200
        ),
        "Exhausting silent refresh after >=3 deferred hits must immediately surface the fallback pill"
    );
    assert!(sm_interactive.reading_sync_verify_needed);
    assert!(!sm_interactive.try_claim_silent_refresh(
        "cell_interactive",
        t0 + 5_200 + READING_SYNC_SILENT_REFRESH_COOLDOWN_MS - 1,
        true
    ));

    // Scenario C: Exceeding READING_SYNC_MAX_PREEMPT_RETRIES degrades cleanly to Exhausted (no infinite loop)
    let mut sm_cap = ScreenTrackStateMachine::default();
    for step in 0..3 {
        let _ = sm_cap.note_timings_hard_challenge_with_silent_capability(
            None,
            "wifi_busy",
            t0 + step * 500,
            true,
        );
    }
    let mut cur_t = t0 + 2_000;
    for attempt in 1..=READING_SYNC_MAX_PREEMPT_RETRIES {
        assert!(sm_cap.try_claim_silent_refresh("wifi_busy", cur_t, true), "attempt {attempt}");
        assert!(!sm_cap.finish_silent_refresh_with_outcome(
            SilentRefreshOutcome::Preempted,
            "wifi_busy",
            cur_t + 500
        ));
        cur_t += READING_SYNC_SILENT_PREEMPT_BACKOFF_MS + 1_000;
    }
    // The (MAX + 1)-th preemption degrades to Exhausted, stamps 15m cooldown, and surfaces the pill
    assert!(sm_cap.try_claim_silent_refresh("wifi_busy", cur_t, true));
    assert!(sm_cap.finish_silent_refresh_with_outcome(
        SilentRefreshOutcome::Preempted,
        "wifi_busy",
        cur_t + 500
    ));
    assert!(sm_cap.reading_sync_verify_needed);
    assert!(!sm_cap.pending_silent_refresh);
}
