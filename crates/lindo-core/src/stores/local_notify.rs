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
        }
    }
}

#[derive(Debug, Default)]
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
            self.reset();
            return LocalNotificationDecision::suppressed("logged_out");
        }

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
            } else {
                let raw_notif_delta = (notifications - self.prev_notifications).max(0);
                // Only treat same-or-higher count with a strictly higher, unseen notification ID as a
                // 1->1 replacement. Reading a top notification (`notifications` decreases and exposes an
                // older lower ID) or cold-start cache backfill (`max_seen_notification_id == 0`) must
                // NEVER trigger a false alert.
                let is_true_id_replacement = raw_notif_delta == 0
                    && notifications > 0
                    && notifications >= self.prev_notifications
                    && self.max_seen_notification_id > 0
                    && obs.latest_notification_id > self.max_seen_notification_id
                    && !self.seen_notification_ids.contains(&obs.latest_notification_id);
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
            } else {
                chat_delta = (chat_unread - self.prev_chat_unread).max(0);
                self.prev_chat_unread = chat_unread;
            }
        }

        if !obs.enabled {
            return LocalNotificationDecision::suppressed("disabled");
        }

        let raw_total = notif_delta.saturating_add(pm_delta).saturating_add(chat_delta);
        if raw_total <= 0 {
            return LocalNotificationDecision::suppressed(if seeded_any {
                "baseline_seeded"
            } else {
                "no_increase"
            });
        }

        if obs.app_in_foreground {
            match obs.active_surface.trim() {
                "messages_notifications" => notif_delta = 0,
                "messages_pm" => pm_delta = 0,
                "messages_chat" => chat_delta = 0,
                _ => {}
            }
        }

        let total_delta = notif_delta.saturating_add(pm_delta).saturating_add(chat_delta);
        if total_delta <= 0 {
            return LocalNotificationDecision::suppressed("active_surface_suppressed");
        }

        if self.last_notified_at_ms > 0
            && now_ms >= self.last_notified_at_ms
            && (now_ms - self.last_notified_at_ms) < cooldown_ms
        {
            return LocalNotificationDecision::suppressed("cooldown");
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

        LocalNotificationDecision {
            should_notify: true,
            title: title.to_string(),
            body,
            route_tab: route_tab.to_string(),
            total_delta,
            reason: "emit".to_string(),
        }
    }
}
