use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const TIMINGS_HARD_CHALLENGE_THRESHOLD: i32 = 3;
pub const READING_SYNC_DISMISS_SNOOZE_MS: i64 = 30 * 60 * 1_000;
pub const READING_SYNC_UNRESOLVED_VERIFY_SNOOZE_MS: i64 = 15 * 60 * 1_000;
pub const READING_SYNC_SILENT_REFRESH_COOLDOWN_MS: i64 = 15 * 60 * 1_000;
pub const READING_SYNC_SILENT_PREEMPT_BACKOFF_MS: i64 = 4_500;
pub const READING_SYNC_MAX_PREEMPT_RETRIES: u8 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SilentRefreshOutcome {
    /// Silent `/challenge` minted a verified new `cf_clearance` and `/session/csrf.json` passed.
    Succeeded,
    /// Foreground user navigation/tap or modal preempted the hidden WebView before completion.
    /// Does NOT burn the 15-minute cooldown; re-arms `pending_silent_refresh` with short backoff.
    Preempted,
    /// Interactive Turnstile required, widget mounted, timed out, or still no clearance after
    /// Stage-2 purge retry. Enters the 15-minute route cooldown and surfaces fallback pill if >=3 hits.
    Exhausted,
}

/// Per-session `POST /topics/timings` backoff (`120s -> 240s -> 300s`, 10 min idle reset, `<4s` dedupe)
/// so background reading sync yields cleanly without stalling foreground reads or chat.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadingTimingBackoffDomain {
    owner: i64,
    until_ms: i64,
    duration_ms: i64,
    last_hit_at_ms: i64,
}

impl Default for ReadingTimingBackoffDomain {
    fn default() -> Self {
        Self {
            owner: -1,
            until_ms: 0,
            duration_ms: 0,
            last_hit_at_ms: 0,
        }
    }
}

impl ReadingTimingBackoffDomain {
    const MIN_BACKOFF_MS: i64 = 120_000;
    const MAX_BACKOFF_MS: i64 = 300_000;
    const IDLE_RESET_MS: i64 = 600_000;
    const DEDUPE_MS: i64 = 4_000;

    pub fn record(&mut self, account: i64, now_ms: i64) -> i64 {
        let elapsed = now_ms - self.last_hit_at_ms;
        if self.duration_ms == 0
            || self.owner != account
            || !(0..=Self::IDLE_RESET_MS).contains(&elapsed)
        {
            self.duration_ms = 0;
        } else if elapsed < Self::DEDUPE_MS {
            return self.remaining(account, now_ms);
        }
        self.owner = account;
        self.last_hit_at_ms = now_ms;
        self.duration_ms =
            (self.duration_ms.saturating_mul(2)).clamp(Self::MIN_BACKOFF_MS, Self::MAX_BACKOFF_MS);
        self.until_ms = now_ms.saturating_add(self.duration_ms);
        self.duration_ms
    }

    pub fn remaining(&self, account: i64, now_ms: i64) -> i64 {
        if self.owner == account && self.until_ms > 0 && now_ms >= self.last_hit_at_ms {
            (self.until_ms - now_ms).clamp(0, Self::MAX_BACKOFF_MS)
        } else {
            0
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Queue flush retry delay for consecutive ScreenTrack verification blocks (`90s -> 180s -> 360s -> 600s`).
pub fn verification_block_delay_ms_for_streak(streak: i32) -> i64 {
    let shift = (streak - 3).max(0).min(3) as u32;
    (90_000i64.saturating_mul(1i64 << shift)).min(600_000)
}

/// Pure Light-DDD state machine for `POST /topics/timings` challenge isolation, network-signature
/// snoozing (`v1.1.76` `f400c19`), non-intrusive verify hint lifecycle, and timing backoff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenTrackStateMachine {
    pub reading_sync_verify_needed: bool,
    pub consecutive_timings_hard_challenges: i32,
    pub dismissed_reading_sync_cf_key: Option<String>,
    pub last_non_empty_timings_cf_key: Option<String>,
    pub force_refresh_clearance_on_next_manual_verify: bool,
    pub has_unresolved_timings_challenge: bool,
    pub reading_sync_verify_armed_in_flight: bool,
    pub reading_sync_snoozed_until_ms: i64,
    pub reading_sync_snoozed_net_sig: String,
    #[serde(default)]
    pub unresolved_verify_snooze_active: bool,
    #[serde(default)]
    pub silent_refresh_in_flight: bool,
    #[serde(default)]
    pub pending_silent_refresh: bool,
    #[serde(default)]
    pub last_silent_refresh_at_ms: i64,
    #[serde(default)]
    pub last_silent_refresh_net_sig: String,
    #[serde(default)]
    pub silent_refresh_preempt_count: u8,
    #[serde(default)]
    pub silent_refresh_retry_not_before_ms: i64,
    #[serde(default)]
    pub silent_refresh_route_sig: String,
    #[serde(default)]
    silent_refresh_claimed_at_ms: i64,
    pub timing_backoff: ReadingTimingBackoffDomain,
}

impl Default for ScreenTrackStateMachine {
    fn default() -> Self {
        Self {
            reading_sync_verify_needed: false,
            consecutive_timings_hard_challenges: 0,
            dismissed_reading_sync_cf_key: None,
            last_non_empty_timings_cf_key: None,
            force_refresh_clearance_on_next_manual_verify: false,
            has_unresolved_timings_challenge: false,
            reading_sync_verify_armed_in_flight: false,
            reading_sync_snoozed_until_ms: 0,
            reading_sync_snoozed_net_sig: String::new(),
            unresolved_verify_snooze_active: false,
            silent_refresh_in_flight: false,
            pending_silent_refresh: false,
            last_silent_refresh_at_ms: 0,
            last_silent_refresh_net_sig: String::new(),
            silent_refresh_preempt_count: 0,
            silent_refresh_retry_not_before_ms: 0,
            silent_refresh_route_sig: String::new(),
            silent_refresh_claimed_at_ms: 0,
            timing_backoff: ReadingTimingBackoffDomain::default(),
        }
    }
}

impl ScreenTrackStateMachine {
    fn normalize_cf_key(carried_cf: Option<&str>) -> String {
        carried_cf
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("__none__")
            .to_string()
    }

    fn should_surface_verify_pill(
        &self,
        cf_key: &str,
        cur_net_sig: &str,
        now_ms: i64,
    ) -> bool {
        if self.consecutive_timings_hard_challenges < TIMINGS_HARD_CHALLENGE_THRESHOLD {
            return false;
        }
        if !self.unresolved_verify_snooze_active
            && self.dismissed_reading_sync_cf_key.as_deref() == Some(cf_key)
        {
            return false;
        }
        // Only a genuinely rotated non-empty ticket after a manual non-empty dismiss may break snooze.
        // Neither an unresolved-verify 15m snooze nor a "__none__" dismiss may be bypassed by a cookie
        // on the same network signature.
        let brand_new_non_empty_ticket = !self.unresolved_verify_snooze_active
            && cf_key != "__none__"
            && self
                .dismissed_reading_sync_cf_key
                .as_deref()
                .is_some_and(|k| k != "__none__" && k != cf_key);
        if !brand_new_non_empty_ticket
            && self.reading_sync_snoozed_until_ms > now_ms
            && self.reading_sync_snoozed_net_sig == cur_net_sig
        {
            return false;
        }
        true
    }

    pub fn is_silent_refresh_viable(&self, cur_net_sig: &str, now_ms: i64) -> bool {
        if self.reading_sync_snoozed_until_ms > now_ms
            && self.reading_sync_snoozed_net_sig == cur_net_sig
        {
            return false;
        }
        if self.last_silent_refresh_at_ms > 0
            && self.last_silent_refresh_net_sig == cur_net_sig
            && now_ms >= self.last_silent_refresh_at_ms
            && now_ms.saturating_sub(self.last_silent_refresh_at_ms)
                < READING_SYNC_SILENT_REFRESH_COOLDOWN_MS
        {
            return false;
        }
        true
    }

    pub fn remaining_silent_preempt_backoff_ms(&self, cur_net_sig: &str, now_ms: i64) -> u64 {
        if self.silent_refresh_retry_not_before_ms > now_ms
            && self.silent_refresh_route_sig == cur_net_sig
        {
            (self.silent_refresh_retry_not_before_ms - now_ms) as u64
        } else {
            0
        }
    }

    pub fn note_timings_hard_challenge(
        &mut self,
        carried_cf: Option<&str>,
        cur_net_sig: &str,
        now_ms: i64,
    ) -> bool {
        self.note_timings_hard_challenge_with_silent_capability(
            carried_cf,
            cur_net_sig,
            now_ms,
            false,
        )
    }

    pub fn note_timings_hard_challenge_with_silent_capability(
        &mut self,
        carried_cf: Option<&str>,
        cur_net_sig: &str,
        now_ms: i64,
        silent_capable: bool,
    ) -> bool {
        self.has_unresolved_timings_challenge = true;
        if !self.silent_refresh_route_sig.is_empty() && self.silent_refresh_route_sig != cur_net_sig
        {
            self.silent_refresh_preempt_count = 0;
            self.silent_refresh_retry_not_before_ms = 0;
        }
        let cf_key = Self::normalize_cf_key(carried_cf);
        if self.reading_sync_snoozed_until_ms > 0
            && (now_ms >= self.reading_sync_snoozed_until_ms
                || self.reading_sync_snoozed_net_sig != cur_net_sig)
        {
            self.reading_sync_snoozed_until_ms = 0;
            self.reading_sync_snoozed_net_sig.clear();
            self.dismissed_reading_sync_cf_key = None;
            self.unresolved_verify_snooze_active = false;
            self.consecutive_timings_hard_challenges = 0;
        }
        if cf_key != "__none__" && self.last_non_empty_timings_cf_key.as_deref() != Some(cf_key.as_str())
        {
            if self.last_non_empty_timings_cf_key.is_some() {
                self.consecutive_timings_hard_challenges = 0;
            }
            self.last_non_empty_timings_cf_key = Some(cf_key.clone());
        }
        self.consecutive_timings_hard_challenges =
            self.consecutive_timings_hard_challenges.saturating_add(1);
        if !self.should_surface_verify_pill(&cf_key, cur_net_sig, now_ms) {
            return false;
        }
        // Suppress surfacing the manual verify pill while silent `/challenge` auto-pass is still
        // viable or actively running on this route; if silent auto-pass exhausts (e.g. interactive
        // Turnstile required), `finish_silent_refresh_with_outcome(Exhausted)` lights the pill.
        if silent_capable
            && (self.silent_refresh_in_flight || self.is_silent_refresh_viable(cur_net_sig, now_ms))
        {
            return false;
        }
        self.reading_sync_verify_needed = true;
        true
    }

    pub fn note_timings_healthy(&mut self) {
        self.consecutive_timings_hard_challenges = 0;
        self.dismissed_reading_sync_cf_key = None;
        self.last_non_empty_timings_cf_key = None;
        self.has_unresolved_timings_challenge = false;
        self.reading_sync_verify_armed_in_flight = false;
        self.reading_sync_snoozed_until_ms = 0;
        self.reading_sync_snoozed_net_sig.clear();
        self.unresolved_verify_snooze_active = false;
        self.pending_silent_refresh = false;
        self.silent_refresh_preempt_count = 0;
        self.silent_refresh_retry_not_before_ms = 0;
        self.reading_sync_verify_needed = false;
    }

    pub fn dismiss_verify_hint(
        &mut self,
        carried_cf: Option<&str>,
        cur_net_sig: &str,
        now_ms: i64,
    ) {
        self.dismissed_reading_sync_cf_key = Some(Self::normalize_cf_key(carried_cf));
        self.reading_sync_snoozed_until_ms = now_ms.saturating_add(READING_SYNC_DISMISS_SNOOZE_MS);
        self.reading_sync_snoozed_net_sig = cur_net_sig.to_string();
        self.unresolved_verify_snooze_active = false;
        self.pending_silent_refresh = false;
        self.silent_refresh_preempt_count = 0;
        self.silent_refresh_retry_not_before_ms = 0;
        self.reading_sync_verify_needed = false;
    }

    pub fn arm_force_verify(&mut self) {
        self.consecutive_timings_hard_challenges = 0;
        self.dismissed_reading_sync_cf_key = None;
        self.reading_sync_snoozed_until_ms = 0;
        self.reading_sync_snoozed_net_sig.clear();
        self.unresolved_verify_snooze_active = false;
        self.pending_silent_refresh = false;
        self.silent_refresh_preempt_count = 0;
        self.silent_refresh_retry_not_before_ms = 0;
        self.force_refresh_clearance_on_next_manual_verify = true;
        self.reading_sync_verify_armed_in_flight = true;
        self.reading_sync_verify_needed = false;
    }

    pub fn on_verification_finished_without_pass(&mut self, cur_net_sig: &str, now_ms: i64) {
        if self.reading_sync_verify_armed_in_flight || self.has_unresolved_timings_challenge {
            self.reading_sync_verify_armed_in_flight = false;
            self.consecutive_timings_hard_challenges = 0;
            self.dismissed_reading_sync_cf_key = self
                .last_non_empty_timings_cf_key
                .clone()
                .or_else(|| Some("__none__".to_string()));
            self.reading_sync_snoozed_until_ms = self
                .reading_sync_snoozed_until_ms
                .max(now_ms.saturating_add(READING_SYNC_UNRESOLVED_VERIFY_SNOOZE_MS));
            self.reading_sync_snoozed_net_sig = cur_net_sig.to_string();
            self.unresolved_verify_snooze_active = true;
            self.pending_silent_refresh = false;
            self.silent_refresh_preempt_count = 0;
            self.silent_refresh_retry_not_before_ms = 0;
            self.reading_sync_verify_needed = false;
        }
    }

    pub fn consume_force_refresh_on_next_manual_verify(&mut self) -> bool {
        let value = self.force_refresh_clearance_on_next_manual_verify;
        self.force_refresh_clearance_on_next_manual_verify = false;
        value
    }

    /// Claims a strictly single-flight, route-scoped silent clearance refresh slot when
    /// `POST /topics/timings` hits a hard CF challenge.
    ///
    /// Does NOT stamp `last_silent_refresh_at_ms` up front: the 15-minute cooldown is committed
    /// ONLY when the attempt completes as `Succeeded` or `Exhausted` (never when `Preempted` by
    /// foreground navigation).
    pub fn try_claim_silent_refresh(
        &mut self,
        cur_net_sig: &str,
        now_ms: i64,
        can_run_now: bool,
    ) -> bool {
        if self.silent_refresh_in_flight {
            return false;
        }
        if !self.is_silent_refresh_viable(cur_net_sig, now_ms) {
            self.pending_silent_refresh = false;
            return false;
        }
        if self.silent_refresh_route_sig != cur_net_sig {
            self.silent_refresh_preempt_count = 0;
            self.silent_refresh_retry_not_before_ms = 0;
        }
        let preempt_backoff_active = self.silent_refresh_retry_not_before_ms > now_ms
            && self.silent_refresh_route_sig == cur_net_sig;
        if !can_run_now || preempt_backoff_active {
            if self.has_unresolved_timings_challenge {
                self.pending_silent_refresh = true;
            }
            return false;
        }
        self.pending_silent_refresh = false;
        self.silent_refresh_in_flight = true;
        self.silent_refresh_route_sig = cur_net_sig.to_string();
        self.silent_refresh_claimed_at_ms = now_ms;
        true
    }

    /// Completes an in-flight silent clearance refresh with explicit outcome semantics.
    /// Returns `true` when an `Exhausted` silent attempt should now surface the deferred
    /// `reading_sync_verify_needed` fallback pill (because >= 3 hard challenges had already accumulated).
    pub fn finish_silent_refresh_with_outcome(
        &mut self,
        outcome: SilentRefreshOutcome,
        cur_net_sig: &str,
        now_ms: i64,
    ) -> bool {
        self.silent_refresh_in_flight = false;
        let eff_sig = if cur_net_sig.is_empty() {
            self.silent_refresh_route_sig.clone()
        } else {
            cur_net_sig.to_string()
        };
        let eff_now = if now_ms > 0 {
            now_ms
        } else {
            self.silent_refresh_claimed_at_ms
        };
        match outcome {
            SilentRefreshOutcome::Succeeded => {
                self.pending_silent_refresh = false;
                self.silent_refresh_preempt_count = 0;
                self.silent_refresh_retry_not_before_ms = 0;
                self.last_silent_refresh_at_ms = eff_now;
                self.last_silent_refresh_net_sig = eff_sig;
                self.note_timings_healthy();
                false
            }
            SilentRefreshOutcome::Preempted => {
                if self.silent_refresh_route_sig != eff_sig {
                    self.silent_refresh_preempt_count = 0;
                    self.silent_refresh_route_sig = eff_sig.clone();
                }
                self.silent_refresh_preempt_count =
                    self.silent_refresh_preempt_count.saturating_add(1);
                if self.silent_refresh_preempt_count <= READING_SYNC_MAX_PREEMPT_RETRIES {
                    self.silent_refresh_retry_not_before_ms =
                        eff_now.saturating_add(READING_SYNC_SILENT_PREEMPT_BACKOFF_MS);
                    self.pending_silent_refresh = self.has_unresolved_timings_challenge;
                    return false;
                }
                self.finish_exhausted_silent_refresh(&eff_sig, eff_now)
            }
            SilentRefreshOutcome::Exhausted => {
                self.finish_exhausted_silent_refresh(&eff_sig, eff_now)
            }
        }
    }

    fn finish_exhausted_silent_refresh(&mut self, eff_sig: &str, eff_now: i64) -> bool {
        self.pending_silent_refresh = false;
        self.silent_refresh_preempt_count = 0;
        self.silent_refresh_retry_not_before_ms = 0;
        self.last_silent_refresh_at_ms = eff_now;
        self.last_silent_refresh_net_sig = eff_sig.to_string();
        if self.has_unresolved_timings_challenge && !self.reading_sync_verify_needed {
            let cf_key = self
                .last_non_empty_timings_cf_key
                .clone()
                .unwrap_or_else(|| "__none__".to_string());
            if self.should_surface_verify_pill(&cf_key, eff_sig, eff_now) {
                self.reading_sync_verify_needed = true;
                return true;
            }
        }
        false
    }

    pub fn finish_silent_refresh(&mut self, succeeded: bool) {
        let sig = self.silent_refresh_route_sig.clone();
        let ts = self.silent_refresh_claimed_at_ms;
        let outcome = if succeeded {
            SilentRefreshOutcome::Succeeded
        } else {
            SilentRefreshOutcome::Exhausted
        };
        let _ = self.finish_silent_refresh_with_outcome(outcome, &sig, ts);
    }

    pub fn reset(&mut self, clear_dismiss: bool) {
        self.consecutive_timings_hard_challenges = 0;
        self.force_refresh_clearance_on_next_manual_verify = false;
        self.has_unresolved_timings_challenge = false;
        self.reading_sync_verify_armed_in_flight = false;
        self.silent_refresh_in_flight = false;
        self.pending_silent_refresh = false;
        self.silent_refresh_preempt_count = 0;
        self.silent_refresh_retry_not_before_ms = 0;
        if clear_dismiss {
            self.dismissed_reading_sync_cf_key = None;
            self.last_non_empty_timings_cf_key = None;
            self.reading_sync_snoozed_until_ms = 0;
            self.reading_sync_snoozed_net_sig.clear();
            self.unresolved_verify_snooze_active = false;
            self.last_silent_refresh_at_ms = 0;
            self.last_silent_refresh_net_sig.clear();
            self.silent_refresh_route_sig.clear();
            self.silent_refresh_claimed_at_ms = 0;
        }
        self.reading_sync_verify_needed = false;
    }

    pub fn status_json(&self) -> Value {
        json!({
            "verifyNeeded": self.reading_sync_verify_needed,
            "consecutiveChallenges": self.consecutive_timings_hard_challenges,
            "forceRefreshArmed": self.force_refresh_clearance_on_next_manual_verify,
            "hasUnresolved": self.has_unresolved_timings_challenge,
            "verifyArmedInFlight": self.reading_sync_verify_armed_in_flight,
            "snoozedUntilMs": self.reading_sync_snoozed_until_ms,
            "snoozedNetSig": self.reading_sync_snoozed_net_sig,
            "silentRefreshInFlight": self.silent_refresh_in_flight,
            "pendingSilentRefresh": self.pending_silent_refresh,
            "lastSilentRefreshAtMs": self.last_silent_refresh_at_ms,
            "silentRefreshPreemptCount": self.silent_refresh_preempt_count,
        })
    }
}
