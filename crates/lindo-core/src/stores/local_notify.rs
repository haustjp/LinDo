// @contract
// Owned state:    LocalNotificationPolicyState (per-scope/account unread baseline, unseen ID ring, cooldown)
// Inputs/Events:  LocalNotificationObservation -> LocalNotificationDecision via evaluate() / reset()
// Forbidden:      OS notification syscalls or platform UI dependencies (pure single-track policy only)
// Log tag:        [store.local_notify]
// Targeted test:  cargo test --manifest-path crates/lindo-core/Cargo.toml --locked --test local_notify_bdd

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const MAX_SEEN_NOTIFICATION_IDS: usize = 128;
const DEFAULT_COOLDOWN_MS: i64 = 5_000;
const MAX_BODY_CHARS: usize = 72;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalNotificationObservation {
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub notifications: i32,
    #[serde(default)]
    pub private_messages: i32,
    #[serde(default)]
    pub chat_unread: i32,
    #[serde(default = "default_true")]
    pub app_in_foreground: bool,
    #[serde(default)]
    pub active_surface: String,
    #[serde(default)]
    pub now_ms: i64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub latest_notification_id: i64,
    #[serde(default)]
    pub latest_actor: String,
    #[serde(default)]
    pub latest_title: String,
    #[serde(default)]
    pub cooldown_ms: i64,
    #[serde(default = "default_true")]
    pub forum_ready: bool,
    #[serde(default = "default_true")]
    pub chat_ready: bool,
    /// True ONLY when this evaluation was triggered directly by a live real-time MessageBus
    /// `/notification/{uid}` push containing an unread `last_notification.id` (never true on
    /// cold-start list cache backfill).
    #[serde(default)]
    pub from_live_push: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalNotificationDecision {
    pub should_notify: bool,
    pub title: String,
    pub body: String,
    pub route_tab: String,
    pub total_delta: i32,
    pub reason: String,
    /// Authoritative total unread badge count (`>= 0`, or `-1` on malformed/invalid payload meaning "no change").
    pub badge_count: i32,
    /// True when all unread messages are cleared (or logged out / notifications disabled) and the host
    /// MUST clear all delivered OS notifications & remove the app icon badge/red dot immediately.
    pub clear_all_delivered: bool,
    /// Specific notification slots (`"notifications"`, `"pm"`, `"chat"`) whose delivered OS banners
    /// MUST be cancelled because their unread count dropped to 0 or the user is actively viewing them.
    pub clear_delivered_slots: Vec<String>,
}

impl LocalNotificationDecision {
    pub(crate) fn suppressed(reason: &str) -> Self {
        Self {
            should_notify: false,
            title: String::new(),
            body: String::new(),
            route_tab: String::new(),
            total_delta: 0,
            reason: reason.to_string(),
            badge_count: -1,
            clear_all_delivered: false,
            clear_delivered_slots: Vec::new(),
        }
    }

    fn suppressed_with_reconcile(
        reason: &str,
        badge_count: i32,
        clear_all_delivered: bool,
        clear_delivered_slots: Vec<String>,
    ) -> Self {
        Self {
            should_notify: false,
            title: String::new(),
            body: String::new(),
            route_tab: String::new(),
            total_delta: 0,
            reason: reason.to_string(),
            badge_count,
            clear_all_delivered,
            clear_delivered_slots,
        }
    }
}

#[derive(Debug)]
pub struct LocalNotificationPolicyState {
    forum_initialized: bool,
    chat_initialized: bool,
    owner: String,
    prev_notifications: i32,
    prev_private_messages: i32,
    prev_chat_unread: i32,
    last_notified_at_ms: i64,
    max_seen_notification_id: i64,
    seen_notification_ids: VecDeque<i64>,
    /// Per-slot dirty flag (`[notifications, pm, chat]`): true until that slot's delivered OS
    /// banner has been cancelled once after cold start or after receiving new unread/alerts.
    slot_needs_clear: [bool; 3],
    /// True once an all-clear has been emitted for the current zero-unread or disabled state,
    /// preventing repeated OS clear calls on idle tab switches or polls.
    all_cleared: bool,
    /// True once a logged-out clear has been emitted so repeated guest evaluations never spam OS clears.
    logout_cleared: bool,
}

impl Default for LocalNotificationPolicyState {
    fn default() -> Self {
        Self {
            forum_initialized: false,
            chat_initialized: false,
            owner: String::new(),
            prev_notifications: 0,
            prev_private_messages: 0,
            prev_chat_unread: 0,
            last_notified_at_ms: 0,
            max_seen_notification_id: 0,
            seen_notification_ids: VecDeque::new(),
            slot_needs_clear: [true, true, true],
            all_cleared: false,
            logout_cleared: false,
        }
    }
}

fn truncate_chars(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = trimmed.chars().take(keep).collect();
    out.push('…');
    out
}

impl LocalNotificationPolicyState {
    pub fn reset(&mut self) {
        self.forum_initialized = false;
        self.chat_initialized = false;
        self.owner.clear();
        self.prev_notifications = 0;
        self.prev_private_messages = 0;
        self.prev_chat_unread = 0;
        self.last_notified_at_ms = 0;
        self.max_seen_notification_id = 0;
        self.seen_notification_ids.clear();
        self.slot_needs_clear = [true, true, true];
        self.all_cleared = false;
        self.logout_cleared = false;
    }

    fn remember_notification_id(&mut self, id: i64) {
        if id <= 0 {
            return;
        }
        if id > self.max_seen_notification_id {
            self.max_seen_notification_id = id;
        }
        if self.seen_notification_ids.contains(&id) {
            return;
        }
        if self.seen_notification_ids.len() >= MAX_SEEN_NOTIFICATION_IDS {
            self.seen_notification_ids.pop_front();
        }
        self.seen_notification_ids.push_back(id);
    }

    pub fn evaluate(&mut self, obs: &LocalNotificationObservation) -> LocalNotificationDecision {
        let owner_norm = obs.owner.trim().to_ascii_lowercase();
        if owner_norm.is_empty() {
            let had_owner = !self.owner.is_empty();
            let should_clear_logout = had_owner || !self.logout_cleared;
            self.reset();
            self.logout_cleared = true;
            return LocalNotificationDecision::suppressed_with_reconcile(
                "logged_out",
                0,
                should_clear_logout,
                if should_clear_logout {
                    vec![
                        "notifications".to_string(),
                        "pm".to_string(),
                        "chat".to_string(),
                    ]
                } else {
                    Vec::new()
                },
            );
        }
        self.logout_cleared = false;

        let notifications = obs.notifications.max(0);
        let private_messages = obs.private_messages.max(0);
        let chat_unread = obs.chat_unread.max(0);
        let now_ms = if obs.now_ms > 0 {
            obs.now_ms
        } else {
            crate::bridge::now_epoch_ms() as i64
        };
        let cooldown_ms = if obs.cooldown_ms > 0 {
            obs.cooldown_ms
        } else {
            DEFAULT_COOLDOWN_MS
        };

        // Account switch: clear previous owner's baselines and watermarks cleanly.
        if self.owner != owner_norm {
            self.reset();
            self.owner = owner_norm;
        }

        let mut seeded_any = false;
        let mut forum_just_seeded = false;
        let mut chat_just_seeded = false;
        let mut notif_delta: i32 = 0;
        let mut pm_delta: i32 = 0;
        let mut chat_delta: i32 = 0;

        // Forum channel (notifications + private messages) seeds independently once `forum_ready`.
        if obs.forum_ready {
            if !self.forum_initialized {
                self.forum_initialized = true;
                self.prev_notifications = notifications;
                self.prev_private_messages = private_messages;
                self.remember_notification_id(obs.latest_notification_id);
                seeded_any = true;
                forum_just_seeded = true;
            } else {
                let raw_notif_delta = (notifications - self.prev_notifications).max(0);
                // Only treat same-or-higher count with a strictly higher, unseen notification ID as a
                // 1->1 replacement. Reading a top notification (`notifications` decreases and exposes an
                // older lower ID) or cold-start cache backfill (`max_seen_notification_id == 0` with
                // `from_live_push == false`) must NEVER trigger a false alert; however, an explicit live
                // MessageBus push (`from_live_push == true`) carrying an unseen unread ID MUST notify
                // even if the user never opened the Notifications list after cold start.
                let id_is_unseen = obs.latest_notification_id > 0
                    && obs.latest_notification_id > self.max_seen_notification_id
                    && !self.seen_notification_ids.contains(&obs.latest_notification_id);
                let is_true_id_replacement = raw_notif_delta == 0
                    && notifications > 0
                    && notifications >= self.prev_notifications
                    && id_is_unseen
                    && (self.max_seen_notification_id > 0 || obs.from_live_push);
                notif_delta = if raw_notif_delta > 0 {
                    raw_notif_delta
                } else if is_true_id_replacement {
                    1
                } else {
                    0
                };
                pm_delta = (private_messages - self.prev_private_messages).max(0);
                self.prev_notifications = notifications;
                self.prev_private_messages = private_messages;
                self.remember_notification_id(obs.latest_notification_id);
            }
        }

        // Chat channel seeds independently once `chat_ready`, preventing cold-start history storms
        // when chat snapshot finishes asynchronously after initial forum load.
        if obs.chat_ready {
            if !self.chat_initialized {
                self.chat_initialized = true;
                self.prev_chat_unread = chat_unread;
                seeded_any = true;
                chat_just_seeded = true;
            } else {
                chat_delta = (chat_unread - self.prev_chat_unread).max(0);
                self.prev_chat_unread = chat_unread;
            }
        }

        let eff_notifications = if obs.forum_ready {
            notifications
        } else {
            self.prev_notifications
        };
        let eff_pm = if obs.forum_ready {
            private_messages
        } else {
            self.prev_private_messages
        };
        let eff_chat = if obs.chat_ready {
            chat_unread
        } else {
            self.prev_chat_unread
        };
        let badge_count = eff_notifications
            .saturating_add(eff_pm)
            .saturating_add(eff_chat);
        if notif_delta > 0 {
            self.slot_needs_clear[0] = true;
        }
        if pm_delta > 0 {
            self.slot_needs_clear[1] = true;
        }
        if chat_delta > 0 {
            self.slot_needs_clear[2] = true;
        }
        if obs.enabled && badge_count > 0 {
            self.all_cleared = false;
            if forum_just_seeded && eff_notifications > 0 {
                self.slot_needs_clear[0] = true;
            }
            if forum_just_seeded && eff_pm > 0 {
                self.slot_needs_clear[1] = true;
            }
            if chat_just_seeded && eff_chat > 0 {
                self.slot_needs_clear[2] = true;
            }
        }

        let active_surface = obs.active_surface.trim();
        let wants_clear_all = !obs.enabled || badge_count == 0;
        let clear_all_delivered = wants_clear_all && !self.all_cleared;
        let mut clear_delivered_slots: Vec<String> = Vec::with_capacity(3);
        if wants_clear_all {
            if clear_all_delivered {
                clear_delivered_slots.push("notifications".to_string());
                clear_delivered_slots.push("pm".to_string());
                clear_delivered_slots.push("chat".to_string());
                self.all_cleared = true;
                self.slot_needs_clear = [false, false, false];
            }
        } else {
            let wants_clear_notif = (obs.forum_ready && notifications == 0)
                || (obs.app_in_foreground && active_surface == "messages_notifications");
            if wants_clear_notif && self.slot_needs_clear[0] {
                clear_delivered_slots.push("notifications".to_string());
                self.slot_needs_clear[0] = false;
            }
            let wants_clear_pm = (obs.forum_ready && private_messages == 0)
                || (obs.app_in_foreground && active_surface == "messages_pm");
            if wants_clear_pm && self.slot_needs_clear[1] {
                clear_delivered_slots.push("pm".to_string());
                self.slot_needs_clear[1] = false;
            }
            let wants_clear_chat = (obs.chat_ready && chat_unread == 0)
                || (obs.app_in_foreground && active_surface == "messages_chat");
            if wants_clear_chat && self.slot_needs_clear[2] {
                clear_delivered_slots.push("chat".to_string());
                self.slot_needs_clear[2] = false;
            }
        }

        if !obs.enabled {
            return LocalNotificationDecision::suppressed_with_reconcile(
                "disabled",
                badge_count,
                clear_all_delivered,
                clear_delivered_slots,
            );
        }

        let raw_total = notif_delta.saturating_add(pm_delta).saturating_add(chat_delta);
        if raw_total <= 0 {
            return LocalNotificationDecision::suppressed_with_reconcile(
                if seeded_any {
                    "baseline_seeded"
                } else {
                    "no_increase"
                },
                badge_count,
                clear_all_delivered,
                clear_delivered_slots,
            );
        }

        if obs.app_in_foreground {
            match active_surface {
                "messages_notifications" => notif_delta = 0,
                "messages_pm" => pm_delta = 0,
                "messages_chat" => chat_delta = 0,
                _ => {}
            }
        }

        let total_delta = notif_delta.saturating_add(pm_delta).saturating_add(chat_delta);
        if total_delta <= 0 {
            return LocalNotificationDecision::suppressed_with_reconcile(
                "active_surface_suppressed",
                badge_count,
                clear_all_delivered,
                clear_delivered_slots,
            );
        }

        if self.last_notified_at_ms > 0
            && now_ms >= self.last_notified_at_ms
            && (now_ms - self.last_notified_at_ms) < cooldown_ms
        {
            return LocalNotificationDecision::suppressed_with_reconcile(
                "cooldown",
                badge_count,
                clear_all_delivered,
                clear_delivered_slots,
            );
        }

        self.last_notified_at_ms = now_ms;

        let route_tab = if chat_delta > 0 && notif_delta == 0 && pm_delta == 0 {
            "chat"
        } else if pm_delta > 0 && notif_delta == 0 && chat_delta == 0 {
            "pm"
        } else if notif_delta > 0 {
            "notifications"
        } else if pm_delta > 0 {
            "pm"
        } else {
            "chat"
        };

        let title = if notif_delta > 0 && pm_delta == 0 && chat_delta == 0 {
            "Lindo · 新消息通知"
        } else if pm_delta > 0 && notif_delta == 0 && chat_delta == 0 {
            "Lindo · 新私信"
        } else if chat_delta > 0 && notif_delta == 0 && pm_delta == 0 {
            "Lindo · 新聊天消息"
        } else {
            "Lindo · 消息中心有新动态"
        };

        let actor = obs.latest_actor.trim();
        let topic_title = obs.latest_title.trim();
        let body = if notif_delta == 1
            && pm_delta == 0
            && chat_delta == 0
            && (!actor.is_empty() || !topic_title.is_empty())
        {
            if !actor.is_empty() && !topic_title.is_empty() {
                truncate_chars(&format!("@{actor} · {topic_title}"), MAX_BODY_CHARS)
            } else if !actor.is_empty() {
                truncate_chars(&format!("@{actor} 发来一条新互动"), MAX_BODY_CHARS)
            } else {
                truncate_chars(topic_title, MAX_BODY_CHARS)
            }
        } else {
            let mut parts: Vec<String> = Vec::new();
            if notif_delta > 0 {
                parts.push(format!("{notif_delta} 条新通知"));
            }
            if pm_delta > 0 {
                parts.push(format!("{pm_delta} 条新私信"));
            }
            if chat_delta > 0 {
                parts.push(format!("{chat_delta} 条新聊天"));
            }
            format!("收到 {}", parts.join("、"))
        };

        match route_tab {
            "pm" => self.slot_needs_clear[1] = true,
            "chat" => self.slot_needs_clear[2] = true,
            _ => self.slot_needs_clear[0] = true,
        }
        self.all_cleared = false;

        LocalNotificationDecision {
            should_notify: true,
            title: title.to_string(),
            body,
            route_tab: route_tab.to_string(),
            total_delta,
            reason: "emit".to_string(),
            badge_count,
            clear_all_delivered: false,
            clear_delivered_slots,
        }
    }
}
