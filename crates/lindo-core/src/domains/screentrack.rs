use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const TIMINGS_HARD_CHALLENGE_THRESHOLD: i32 = 3;
pub const READING_SYNC_DISMISS_SNOOZE_MS: i64 = 30 * 60 * 1_000;
pub const READING_SYNC_UNRESOLVED_VERIFY_SNOOZE_MS: i64 = 15 * 60 * 1_000;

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

/// Pure in-memory health counters for `POST /topics/timings` diagnostic reporting.
/// Exposed as a single compact `TimingsSync` header line so diagnostics immediately distinguish
/// healthy syncs (`ok>0`) from CF 403 blocks, 429 limits, transport aborts (`netErr`), and
/// local backoff firewall skips (`backoffSkip`) without spamming log entries.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimingsSyncHealthStats {
    #[serde(default)]
    pub ok_count: u64,
    #[serde(default)]
    pub cf_403_count: u64,
    #[serde(default)]
    pub rl_429_count: u64,
    #[serde(default)]
    pub net_err_count: u64,
    #[serde(default)]
    pub backoff_skip_count: u64,
    #[serde(default)]
    pub other_err_count: u64,
    #[serde(default)]
    pub last_ok_epoch_ms: i64,
    #[serde(default)]
    pub last_err_epoch_ms: i64,
    #[serde(default)]
    pub last_err_code: String,
}

impl TimingsSyncHealthStats {
    pub fn record_ok(&mut self, now_ms: i64) {
        self.ok_count = self.ok_count.saturating_add(1);
        self.last_ok_epoch_ms = now_ms.max(0);
    }

    pub fn record_cf_403(&mut self, now_ms: i64) {
        self.cf_403_count = self.cf_403_count.saturating_add(1);
        self.last_err_epoch_ms = now_ms.max(0);
        self.last_err_code = "403_cf".to_string();
    }

    pub fn record_rate_limit_429(&mut self, now_ms: i64) {
        self.rl_429_count = self.rl_429_count.saturating_add(1);
        self.last_err_epoch_ms = now_ms.max(0);
        self.last_err_code = "429".to_string();
    }

    pub fn record_net_err(&mut self, now_ms: i64, code: &str) {
        self.net_err_count = self.net_err_count.saturating_add(1);
        self.last_err_epoch_ms = now_ms.max(0);
        self.last_err_code = if code.trim().is_empty() {
            "net_0".to_string()
        } else {
            code.trim().to_string()
        };
    }

    pub fn record_backoff_skip(&mut self) {
        self.backoff_skip_count = self.backoff_skip_count.saturating_add(1);
    }

    pub fn record_other_err(&mut self, now_ms: i64, status: u16) {
        self.other_err_count = self.other_err_count.saturating_add(1);
        self.last_err_epoch_ms = now_ms.max(0);
        self.last_err_code = if status == 0 {
            "other".to_string()
        } else {
            format!("http_{status}")
        };
    }

    pub fn format_diag_line(&self, now_ms: i64) -> String {
        let last_ok_age = if self.last_ok_epoch_ms > 0 && now_ms >= self.last_ok_epoch_ms {
            format!("{}s", (now_ms - self.last_ok_epoch_ms) / 1_000)
        } else {
            "none".to_string()
        };
        let last_err = if self.last_err_code.is_empty() {
            "none".to_string()
        } else if self.last_err_epoch_ms > 0 && now_ms >= self.last_err_epoch_ms {
            format!(
                "{}({}s)",
                self.last_err_code,
                (now_ms - self.last_err_epoch_ms) / 1_000
            )
        } else {
            self.last_err_code.clone()
        };
        format!(
            "ok={} cf403={} rl429={} netErr={} backoffSkip={} otherErr={} lastOkAge={} lastErr={}",
            self.ok_count,
            self.cf_403_count,
            self.rl_429_count,
            self.net_err_count,
            self.backoff_skip_count,
            self.other_err_count,
            last_ok_age,
            last_err
        )
    }
}

/// Pure Light-DDD state machine for `POST /topics/timings` challenge isolation, network-signature
/// snoozing, user-initiated verification hint, timing backoff, and diagnostic health counters.
/// Reading sync NEVER triggers background/hidden challenges or Turnstile refreshes.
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
    pub timing_backoff: ReadingTimingBackoffDomain,
    #[serde(default)]
    pub health: TimingsSyncHealthStats,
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
            timing_backoff: ReadingTimingBackoffDomain::default(),
            health: TimingsSyncHealthStats::default(),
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
        _silent_capable: bool,
    ) -> bool {
        self.has_unresolved_timings_challenge = true;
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
        if cf_key != "__none__"
            && self.last_non_empty_timings_cf_key.as_deref() != Some(cf_key.as_str())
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
        // Only surface a restrained, user-initiated manual verification hint after 3 confirmed
        // remote CF 403 challenges; never trigger background/hidden challenge refreshes.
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
        self.reading_sync_verify_needed = false;
    }

    pub fn arm_force_verify(&mut self) {
        self.consecutive_timings_hard_challenges = 0;
        self.dismissed_reading_sync_cf_key = None;
        self.reading_sync_snoozed_until_ms = 0;
        self.reading_sync_snoozed_net_sig.clear();
        self.unresolved_verify_snooze_active = false;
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
            self.reading_sync_verify_needed = false;
        }
    }

    pub fn consume_force_refresh_on_next_manual_verify(&mut self) -> bool {
        let value = self.force_refresh_clearance_on_next_manual_verify;
        self.force_refresh_clearance_on_next_manual_verify = false;
        value
    }

    pub fn reset(&mut self, clear_dismiss: bool) {
        self.consecutive_timings_hard_challenges = 0;
        self.force_refresh_clearance_on_next_manual_verify = false;
        self.has_unresolved_timings_challenge = false;
        self.reading_sync_verify_armed_in_flight = false;
        if clear_dismiss {
            self.dismissed_reading_sync_cf_key = None;
            self.last_non_empty_timings_cf_key = None;
            self.reading_sync_snoozed_until_ms = 0;
            self.reading_sync_snoozed_net_sig.clear();
            self.unresolved_verify_snooze_active = false;
        }
        self.reading_sync_verify_needed = false;
    }

    /// Network route / interface switch: clear stale snooze, challenge streak, and backoff so
    /// the new route is evaluated cleanly, while preserving cumulative session health counters.
    /// Returns `true` if a previously visible manual verify hint should now be hidden.
    pub fn on_network_changed(&mut self) -> bool {
        let was_visible = self.reading_sync_verify_needed;
        self.reset(true);
        self.timing_backoff.reset();
        was_visible
    }

    /// Account switch / logout: reset challenge state, backoff, and session health counters.
    pub fn reset_for_session_change(&mut self, clear_dismiss: bool) -> bool {
        let was_visible = self.reading_sync_verify_needed;
        self.reset(clear_dismiss);
        self.timing_backoff.reset();
        self.health = TimingsSyncHealthStats::default();
        was_visible
    }

    pub fn status_json_at(&self, now_ms: i64) -> Value {
        json!({
            "verifyNeeded": self.reading_sync_verify_needed,
            "consecutiveChallenges": self.consecutive_timings_hard_challenges,
            "forceRefreshArmed": self.force_refresh_clearance_on_next_manual_verify,
            "hasUnresolved": self.has_unresolved_timings_challenge,
            "verifyArmedInFlight": self.reading_sync_verify_armed_in_flight,
            "snoozedUntilMs": self.reading_sync_snoozed_until_ms,
            "snoozedNetSig": self.reading_sync_snoozed_net_sig,
            "timingsSyncDiag": self.health.format_diag_line(now_ms),
            "timingsHealth": {
                "ok": self.health.ok_count,
                "cf403": self.health.cf_403_count,
                "rl429": self.health.rl_429_count,
                "netErr": self.health.net_err_count,
                "backoffSkip": self.health.backoff_skip_count,
                "otherErr": self.health.other_err_count,
                "lastOkEpochMs": self.health.last_ok_epoch_ms,
                "lastErrEpochMs": self.health.last_err_epoch_ms,
                "lastErrCode": self.health.last_err_code,
            },
        })
    }

    pub fn status_json(&self) -> Value {
        self.status_json_at(crate::bridge::now_epoch_ms() as i64)
    }
}
