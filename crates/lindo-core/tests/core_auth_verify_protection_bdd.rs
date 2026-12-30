use lindo_core::domains::session_auth::{
    ServerSessionExpiryDecision, SessionAuthStateMachine, SessionTokenSyncDecision,
};
use lindo_core::domains::verify_routing::{
    decide_in_place_network_switch, decide_in_place_network_switch_with_loop_state,
    BlockedPathReprobeDecision, VerifySessionStateMachine,
};
use lindo_core::net_policy::ChallengeLoopDetector;

#[test]
fn bdd_server_denied_token_blocks_routine_reseed_allows_single_probe_and_revoked_never_reseeds() {
    // Given: a logged-in account whose persisted `_t` has NOT been denied by Discourse
    let mut auth = SessionAuthStateMachine::default();
    let dead_tok = "tok_server_expired_4e2825";
    let fresh_tok = "tok_fresh_rotated_99aa11";

    // Cold-start / XPC transient miss MUST remain restorable for unproven tokens
    assert!(auth.can_reseed_token(dead_tok, false));
    assert!(auth.can_reseed_token(dead_tok, true));

    // When: Discourse denies `dead_tok` on `/session/current.json` (unchallenged 404/guest)
    auth.note_token_server_denied(dead_tok);

    // Then: routine cookie sync / replay / verify-open MUST NOT resurrect `dead_tok`,
    // while a guarded session confirmation probe (`for_session_probe = true`) is still allowed
    // so `confirm-session-expiry.js` can verify with `browserHasT=true`.
    assert!(!auth.can_reseed_token(dead_tok, false));
    assert!(auth.can_reseed_token(dead_tok, true));
    // A distinct fresh rotated token is completely unaffected.
    assert!(auth.can_reseed_token(fresh_tok, false));

    // And When: authoritative session expiry confirms and revokes `dead_tok`
    auth.note_token_revoked(dead_tok);

    // Then: `dead_tok` can NEVER be re-seeded again, not even for a session probe.
    assert!(!auth.can_reseed_token(dead_tok, false));
    assert!(!auth.can_reseed_token(dead_tok, true));

    // And When: another token was only transiently marked `server_denied` and later passes `/session/current.json` 200
    auth.note_token_server_denied(fresh_tok);
    assert!(!auth.can_reseed_token(fresh_tok, false));
    auth.note_authenticated_evidence_for_token(fresh_tok);
    assert!(auth.can_reseed_token(fresh_tok, false));

    // And a fresh login clears transient `server_denied` entries while keeping confirmed `revoked` blocked
    auth.note_token_server_denied(fresh_tok);
    auth.note_login_committed(50_000);
    assert!(auth.can_reseed_token(fresh_tok, false));
    assert!(!auth.can_reseed_token(dead_tok, true));
}

#[test]
fn bdd_verify_reprobe_non_challenge_auth_denial_routes_to_auth_denied_never_complete() {
    // Given: `/session/csrf.json` passed (Cloudflare cleared), then reprobe of `/notifications.json`
    // returns non-challenge HTTP 403 `{"error_type":"not_logged_in"}` (`probe_unauthenticated = true`)
    // or HTTP 401.
    // When / Then: decision MUST be `AuthDenied` (NEVER `Complete`!) both before and after `/challenge`.
    assert_eq!(
        VerifySessionStateMachine::decide_challenged_path_reprobe_with_auth(403, false, true, false),
        BlockedPathReprobeDecision::AuthDenied
    );
    assert_eq!(
        VerifySessionStateMachine::decide_challenged_path_reprobe_with_auth(403, false, true, true),
        BlockedPathReprobeDecision::AuthDenied
    );
    assert_eq!(
        VerifySessionStateMachine::decide_challenged_path_reprobe_with_auth(401, false, false, false),
        BlockedPathReprobeDecision::AuthDenied
    );

    // Contrast invariants:
    // - Challenge 403 still escalates to `/challenge` once, then path-scoped rate limits.
    assert_eq!(
        VerifySessionStateMachine::decide_challenged_path_reprobe_with_auth(403, true, false, false),
        BlockedPathReprobeDecision::EscalateToChallengeRoute
    );
    assert_eq!(
        VerifySessionStateMachine::decide_challenged_path_reprobe_with_auth(403, true, false, true),
        BlockedPathReprobeDecision::PathScopedRateLimit
    );
    // - HTTP 429 always arms path-scoped rate limit.
    assert_eq!(
        VerifySessionStateMachine::decide_challenged_path_reprobe_with_auth(429, true, false, false),
        BlockedPathReprobeDecision::PathScopedRateLimit
    );
    // - Non-auth business 403 (e.g. restricted private topic without `not_logged_in`) and 200 still complete.
    assert_eq!(
        VerifySessionStateMachine::decide_challenged_path_reprobe_with_auth(403, false, false, false),
        BlockedPathReprobeDecision::Complete
    );
    assert_eq!(
        VerifySessionStateMachine::decide_challenged_path_reprobe_with_auth(200, false, false, false),
        BlockedPathReprobeDecision::Complete
    );
}

#[test]
fn bdd_post_verify_immediate_single_429_preserves_sticky_ip_edge_affinity() {
    let mut det = ChallengeLoopDetector::default();
    let t0 = 1_798_286_597_000u64;

    // Given: a pre-verify `challenge-429` triggered verification, then verification JUST passed at `t0`
    // (including a `< 2_000ms` host+core double-report that MUST be deduplicated)
    det.note_challenge_429(t0 - 8_000);
    det.note_verify_passed(t0);
    det.note_verify_passed(t0 + 600);

    // When: a SINGLE transient post-verify `challenge-429` arrives at 2s, 11s, OR 44s (`short_post_pass`)
    det.note_challenge_429(t0 + 2_000);

    // Then: Core MUST NOT rotate `stickyIp` on a single post-pass 429 — neither inside `<10s` settle
    // grace NOR at `11s` / `44s` (`10s..=300s`), even though the 10-minute ring holds the pre-verify hit!
    assert!(!det.is_loop_detected(t0 + 2_000));
    assert!(!det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 2_000));
    assert!(!det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 11_000));
    assert!(!det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 44_000));

    // When: a 2nd distinct POST-PASS challenge-429 arrives at 46s -> rotates sticky IP once (with 60s debounce)
    det.note_challenge_429(t0 + 46_000);
    assert!(det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 46_000));
    assert!(!det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 60_000));

    // Inside the 10s window, 2 distinct POST-PASS challenge-429 hits still escape a bad edge node
    det.reset_all();
    det.note_challenge_429(t0 - 8_000);
    det.note_verify_passed(t0);
    det.note_challenge_429(t0 + 2_000);
    assert!(!det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 2_000));
    det.note_challenge_429(t0 + 4_000);
    assert!(det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 4_000));

    // And >= 2 distinct POST-PASS foreground/write hard 403/503 CF challenges ALSO rotate sticky IP
    det.reset_all();
    det.note_verify_passed(t0);
    det.note_foreground_hard_challenge(t0 + 15_000);
    assert!(!det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 15_000));
    det.note_foreground_hard_challenge(t0 + 30_000);
    assert!(det.should_rotate_ech_sticky_ip_on_challenge_429(true, false, t0 + 30_000));
}

#[test]
fn bdd_in_place_network_switch_triggers_proxy_multi_exit_with_standard_challenge_copy_when_loop_active() {
    // Given: production challenge error text is fixed `"需要完成站点验证"`, user is on system/proxy route
    // (`ech_mode = "smart_auto"`), ECH is supported, and `has_ineffective_clearance_or_loop` is true
    let without_loop = decide_in_place_network_switch_with_loop_state(
        false,
        false,
        403,
        0,
        true, // is_cf_challenge
        "需要完成站点验证",
        true, // ech_supported
        "smart_auto",
        true, // proxy_or_vpn_active
        false,
        false,
    );
    assert!(
        !without_loop.show,
        "first-time ordinary CF challenge without ineffective clearance or loop must not nag to switch network"
    );

    let with_loop = decide_in_place_network_switch_with_loop_state(
        false,
        false,
        403,
        0,
        true, // is_cf_challenge
        "需要完成站点验证",
        true, // ech_supported
        "smart_auto",
        true, // proxy_or_vpn_active
        false,
        true, // has_ineffective_clearance_or_loop
    );
    assert!(with_loop.show);
    assert_eq!(with_loop.reason, "proxy_multi_exit");
    assert_eq!(with_loop.recommended_mode, "ech_force_direct");
}

#[test]
fn bdd_core_invariants_missing_t_never_logs_out_and_auth_403_never_shows_vpn_switch_card() {
    // Invariant 1: Missing `_t` in browser CookieStore NEVER logs out a logged-in user
    assert_eq!(
        SessionAuthStateMachine::evaluate_cookie_jar_t_sync(
            Some("tok_live_v1"),
            &[],
            true,
            false,
            false,
        ),
        SessionTokenSyncDecision::PreservePersistedToken
    );
    let mut auth = SessionAuthStateMachine::default();
    assert_eq!(
        auth.evaluate_server_expiry_evidence(true, false, false, 200, false, true, 100_000),
        ServerSessionExpiryDecision::IgnoreNonAuthoritative
    );

    // Invariant 2: Non-challenge HTTP 403 `not_logged_in` MUST NEVER suggest switching VPN / network mode
    let decision = decide_in_place_network_switch(
        false,
        false,
        403,
        0,
        false,
        "登录态已失效，请重新登录",
        true,
        "ech_force_direct",
        true,
        false,
    );
    assert!(!decision.show);
    assert_eq!(decision.suppress_reason, "auth_or_business_error");
}

#[test]
fn bdd_sticky_ip_rotation_non_destructive_cf_authority_linkage_and_chromium_ua_parser() {
    use lindo_core::net_policy::{parse_chromium_major_from_ua, CfClearanceAuthority};

    let t0 = 1_798_375_000_000u64;
    let mut auth = CfClearanceAuthority::default();
    auth.confirm_healthy("cf_same_asn_ticket", t0);
    assert!(auth.has_healthy_incumbent());
    assert!(!auth.is_sticky_ip_rotation_unconfirmed());

    // Scenario A: `sticky_ip` rotates within the same Cloudflare ASN, and the next request returns 200 OK.
    // Core MUST keep `cf_same_asn_ticket` healthy without forcing an unnecessary Turnstile solve!
    auth.note_sticky_ip_rotated();
    assert!(auth.has_healthy_incumbent());
    assert!(auth.is_sticky_ip_rotation_unconfirmed());
    auth.confirm_healthy("cf_same_asn_ticket", t0 + 1_500);
    assert!(auth.has_healthy_incumbent());
    assert!(!auth.is_sticky_ip_rotation_unconfirmed());

    // Scenario B: `sticky_ip` rotates to a different PoP that challenges `cf_same_asn_ticket`.
    // Core immediately marks it challenged and clears the unconfirmed flag for upfront Stage-1 purge.
    auth.note_sticky_ip_rotated();
    assert!(auth.is_sticky_ip_rotation_unconfirmed());
    auth.note_challenged(Some("cf_same_asn_ticket"));
    assert!(!auth.has_healthy_incumbent());
    assert!(auth.is_challenged("cf_same_asn_ticket"));
    assert!(!auth.is_sticky_ip_rotation_unconfirmed());

    // Scenario C: Windows WebView2 & Android Chromium major version extraction
    assert_eq!(
        parse_chromium_major_from_ua(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36 Edg/134.0.0.0"
        ),
        Some(134)
    );
    assert_eq!(
        parse_chromium_major_from_ua(
            "Mozilla/5.0 (Linux; Android 16; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.7204.63 Mobile Safari/537.36"
        ),
        Some(159)
    );
    assert_eq!(
        parse_chromium_major_from_ua(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Safari/605.1.15"
        ),
        None
    );
}

#[test]
fn bdd_desktop_post_login_settle_policy_requires_rt_rotation_or_post_finish_window_before_neutralize() {
    use lindo_core::domains::session_auth::PostLoginSettleDecision;

    // Given: Desktop just finished login (`identity_ready` at 90ms while `loading == true`)
    // When: evaluated immediately at 100ms before page finishes or `_rt` rotates
    // Then: MUST Continue (NEVER neutralize/stop the page at 90ms while Discourse fingerprint runs!)
    assert_eq!(
        SessionAuthStateMachine::evaluate_post_login_settle_tick(100, None, false, true),
        PostLoginSettleDecision::Continue
    );
    // Even right after `loading == false` (pageFinished = 500ms), MUST keep document alive for fingerprint settle
    assert_eq!(
        SessionAuthStateMachine::evaluate_post_login_settle_tick(1_500, Some(500), true, true),
        PostLoginSettleDecision::Continue
    );
    // Once `_rt` rotated AND page has been finished for >= 3000ms -> complete settle & allow neutralize/park
    assert_eq!(
        SessionAuthStateMachine::evaluate_post_login_settle_tick(3_800, Some(3_000), true, true),
        PostLoginSettleDecision::Complete("rt_rotated_and_settled")
    );
    // Without observed `_rt` rotation, keep alive until pageFinished >= 6500ms before neutralizing
    assert_eq!(
        SessionAuthStateMachine::evaluate_post_login_settle_tick(6_000, Some(5_900), false, true),
        PostLoginSettleDecision::Continue
    );
    assert_eq!(
        SessionAuthStateMachine::evaluate_post_login_settle_tick(7_000, Some(6_500), false, true),
        PostLoginSettleDecision::Complete("post_finish_settled")
    );
    // Hard ceiling at 18_000ms prevents indefinite memory retention if a subresource stalls
    assert_eq!(
        SessionAuthStateMachine::evaluate_post_login_settle_tick(18_000, None, false, true),
        PostLoginSettleDecision::Complete("hard_cap_reached")
    );
    // Session change / logout / new verification immediately aborts settle without neutralizing
    assert_eq!(
        SessionAuthStateMachine::evaluate_post_login_settle_tick(4_000, Some(3_500), true, false),
        PostLoginSettleDecision::AbortSessionChanged
    );
}
