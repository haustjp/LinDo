use lindo_core::net::command_dispatch::dispatch_sync_command;
use serde_json::{json, Value};

fn eval(scope: &str, payload: Value) -> Value {
    let mut obj = payload.as_object().cloned().unwrap_or_default();
    obj.insert("scope".to_string(), json!(scope));
    dispatch_sync_command("ug_local_notify_evaluate", &Value::Object(obj))
        .expect("ug_local_notify_evaluate must return a decision")
}

fn reset(scope: &str) {
    let _ = dispatch_sync_command("ug_local_notify_reset", &json!({ "scope": scope }));
}

#[test]
fn bdd_cold_start_baseline_never_spams_then_new_reply_emits_rich_local_notification() {
    let scope = "bdd_local_notify_cold_start";
    reset(scope);

    // Given: user launches app with 3 pre-existing unread notifications
    let boot = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 3,
            "privateMessages": 1,
            "chatUnread": 2,
            "appInForeground": true,
            "activeSurface": "home",
            "nowMs": 100_000,
            "latestNotificationId": 500
        }),
    );
    assert_eq!(boot["shouldNotify"], false);
    assert_eq!(boot["reason"], "baseline_seeded");

    // When: a brand-new reply arrives while user is browsing Home
    let reply = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 4,
            "privateMessages": 1,
            "chatUnread": 2,
            "appInForeground": true,
            "activeSurface": "home",
            "nowMs": 110_000,
            "latestNotificationId": 501,
            "latestActor": "neo",
            "latestTitle": "Lindo 新版本体验反馈"
        }),
    );

    // Then: local OS notification emits cleanly routed to notifications tab with actor + title
    assert_eq!(reply["shouldNotify"], true);
    assert_eq!(reply["routeTab"], "notifications");
    assert_eq!(reply["totalDelta"], 1);
    assert_eq!(reply["title"], "Lindo · 新消息通知");
    assert_eq!(reply["body"], "@neo · Lindo 新版本体验反馈");
}

#[test]
fn bdd_foreground_active_surface_suppresses_same_tab_but_alerts_other_channels() {
    let scope = "bdd_local_notify_surface";
    reset(scope);

    eval(
        scope,
        json!({
            "owner": "alice",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "messages_notifications",
            "nowMs": 100_000
        }),
    );

    // Same-tab notification while viewing Notifications in foreground -> suppressed
    let same_tab = eval(
        scope,
        json!({
            "owner": "alice",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "messages_notifications",
            "nowMs": 110_000
        }),
    );
    assert_eq!(same_tab["shouldNotify"], false);
    assert_eq!(same_tab["reason"], "active_surface_suppressed");

    // New chat message arriving while viewing Notifications -> alerts and routes to chat
    let other_tab = eval(
        scope,
        json!({
            "owner": "alice",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 2,
            "appInForeground": true,
            "activeSurface": "messages_notifications",
            "nowMs": 120_000
        }),
    );
    assert_eq!(other_tab["shouldNotify"], true);
    assert_eq!(other_tab["routeTab"], "chat");
    assert_eq!(other_tab["totalDelta"], 2);
    assert_eq!(other_tab["title"], "Lindo · 新聊天消息");
    assert_eq!(other_tab["body"], "收到 2 条新聊天");

    // Backgrounded app alerts even if activeSurface was messages_notifications
    let bg = eval(
        scope,
        json!({
            "owner": "alice",
            "notifications": 2,
            "privateMessages": 0,
            "chatUnread": 2,
            "appInForeground": false,
            "activeSurface": "messages_notifications",
            "nowMs": 130_000
        }),
    );
    assert_eq!(bg["shouldNotify"], true);
    assert_eq!(bg["routeTab"], "notifications");
}

#[test]
fn bdd_same_count_replacement_unseen_id_cooldown_and_account_switch_isolation() {
    let scope = "bdd_local_notify_id_cooldown_switch";
    reset(scope);

    // Seed baseline with 1 unread notification (id=900)
    eval(
        scope,
        json!({
            "owner": "bob",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "home",
            "nowMs": 200_000,
            "latestNotificationId": 900
        }),
    );

    // 1 -> 1 replacement with a brand-new unseen notification id=901 must still notify
    let replaced = eval(
        scope,
        json!({
            "owner": "bob",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "home",
            "nowMs": 210_000,
            "latestNotificationId": 901,
            "latestActor": "trinity",
            "latestTitle": "新回复"
        }),
    );
    assert_eq!(replaced["shouldNotify"], true);
    assert_eq!(replaced["totalDelta"], 1);

    // Cooldown (< 5s) suppresses rapid-fire duplicate burst
    let burst = eval(
        scope,
        json!({
            "owner": "bob",
            "notifications": 1,
            "privateMessages": 1,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "home",
            "nowMs": 212_000
        }),
    );
    assert_eq!(burst["shouldNotify"], false);
    assert_eq!(burst["reason"], "cooldown");

    // Switching account reseeds cleanly without firing for the new account's existing backlog
    let switched = eval(
        scope,
        json!({
            "owner": "charlie",
            "notifications": 5,
            "privateMessages": 2,
            "chatUnread": 3,
            "appInForeground": true,
            "activeSurface": "home",
            "nowMs": 230_000
        }),
    );
    assert_eq!(switched["shouldNotify"], false);
    assert_eq!(switched["reason"], "baseline_seeded");

    // Count drop re-arms baseline so subsequent arrival notifies
    let read_all = eval(
        scope,
        json!({
            "owner": "charlie",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "home",
            "nowMs": 240_000
        }),
    );
    assert_eq!(read_all["shouldNotify"], false);
    assert_eq!(read_all["reason"], "no_increase");

    let next_pm = eval(
        scope,
        json!({
            "owner": "charlie",
            "notifications": 0,
            "privateMessages": 1,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "home",
            "nowMs": 250_000
        }),
    );
    assert_eq!(next_pm["shouldNotify"], true);
    assert_eq!(next_pm["routeTab"], "pm");
    assert_eq!(next_pm["title"], "Lindo · 新私信");
}

#[test]
fn bdd_read_decrement_and_cold_cache_backfill_and_async_chat_ready_never_spam() {
    let scope = "bdd_local_notify_watermarks";
    reset(scope);

    // 1. Cold start: forum ready with 2 unread notifications (cache list not populated yet -> latestNotificationId=0),
    //    while async chat snapshot is NOT ready yet (`chatReady=false`).
    let cold = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 2,
            "privateMessages": 0,
            "chatUnread": 0,
            "forumReady": true,
            "chatReady": false,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 300_000,
            "latestNotificationId": 0
        }),
    );
    assert_eq!(cold["shouldNotify"], false);
    assert_eq!(cold["reason"], "baseline_seeded");

    // 2. Notification list cache backfills top unread ID=501 (count still 2) -> MUST NOT alert
    let backfill = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 2,
            "privateMessages": 0,
            "chatUnread": 0,
            "forumReady": true,
            "chatReady": false,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 306_000,
            "latestNotificationId": 501,
            "latestActor": "alice",
            "latestTitle": "历史帖子"
        }),
    );
    assert_eq!(backfill["shouldNotify"], false);
    assert_eq!(backfill["reason"], "no_increase");

    // 3. Async chat snapshot arrives with 3 historical unreads (`chatReady=true`) -> seeds chat silently, NO spam!
    let chat_seed = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 2,
            "privateMessages": 0,
            "chatUnread": 3,
            "forumReady": true,
            "chatReady": true,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 312_000,
            "latestNotificationId": 501
        }),
    );
    assert_eq!(chat_seed["shouldNotify"], false);
    assert_eq!(chat_seed["reason"], "baseline_seeded");

    // 4. User reads notification 501 in topic reader -> count drops 2 -> 1 exposing older unread ID=500 (< 501) -> MUST NOT alert!
    let read_top = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 3,
            "forumReady": true,
            "chatReady": true,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 320_000,
            "latestNotificationId": 500,
            "latestActor": "old_user",
            "latestTitle": "更早历史通知"
        }),
    );
    assert_eq!(read_top["shouldNotify"], false);
    assert_eq!(read_top["reason"], "no_increase");

    // 5. Duplicate poll with same ID=500 -> no_increase; notifications=0 with stale ID -> no_increase
    let dup = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 3,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 330_000,
            "latestNotificationId": 500
        }),
    );
    assert_eq!(dup["shouldNotify"], false);
    assert_eq!(dup["reason"], "no_increase");

    // 6. Genuine 1->1 replacement with strictly higher unseen ID=502 -> alerts!
    let true_replace = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 3,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 340_000,
            "latestNotificationId": 502,
            "latestActor": "neo",
            "latestTitle": "全新回复"
        }),
    );
    assert_eq!(true_replace["shouldNotify"], true);
    assert_eq!(true_replace["routeTab"], "notifications");
    assert!(true_replace["body"].as_str().unwrap().contains("@neo"));

    // 7. Genuine new chat message after chat was seeded (3 -> 4) -> alerts routed to chat!
    let real_chat = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 4,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 350_000,
            "latestNotificationId": 502
        }),
    );
    assert_eq!(real_chat["shouldNotify"], true);
    assert_eq!(real_chat["routeTab"], "chat");
}

#[test]
fn bdd_cross_channel_merge_surfaces_logout_relogin_ntp_and_invalid_payload() {
    let scope = "bdd_local_notify_edges";
    reset(scope);

    // Seed baseline
    let _ = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 3,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 400_000,
            "latestNotificationId": 700
        }),
    );

    // Cross-channel decrease + increase: notif drops 3->1 while chat increases 0->1 -> still notifies chat!
    let cross = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 1,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 410_000,
            "latestNotificationId": 699
        }),
    );
    assert_eq!(cross["shouldNotify"], true);
    assert_eq!(cross["routeTab"], "chat");
    assert_eq!(cross["totalDelta"], 1);

    // Malformed payload (non-numeric notifications) must return invalid_payload WITHOUT wiping baseline
    let malformed = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": "not_a_number",
            "nowMs": 412_000
        }),
    );
    assert_eq!(malformed["shouldNotify"], false);
    assert_eq!(malformed["reason"], "invalid_payload");

    // Cooldown recovery (>= 5s) + multi-channel combined alert (notif + pm) -> combined title, routeTab=notifications
    let combined = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 2,
            "privateMessages": 2,
            "chatUnread": 1,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 420_000,
            "latestNotificationId": 701
        }),
    );
    assert_eq!(combined["shouldNotify"], true);
    assert_eq!(combined["title"], "Lindo · 消息中心有新动态");
    assert_eq!(combined["routeTab"], "notifications");
    assert_eq!(combined["totalDelta"], 3);
    assert!(combined["body"].as_str().unwrap().contains("1 条新通知"));
    assert!(combined["body"].as_str().unwrap().contains("2 条新私信"));

    // NTP backward clock jump (nowMs < last_notified_at_ms) must NOT lock out future alerts
    let after_ntp = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 2,
            "privateMessages": 3,
            "chatUnread": 1,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 390_000,
            "latestNotificationId": 701
        }),
    );
    assert_eq!(after_ntp["shouldNotify"], true);
    assert_eq!(after_ntp["routeTab"], "pm");

    // Foreground suppression for messages_pm and messages_chat, plus enabled=false
    let pm_sup = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 2,
            "privateMessages": 4,
            "chatUnread": 1,
            "appInForeground": true,
            "activeSurface": "messages_pm",
            "nowMs": 450_000,
            "latestNotificationId": 701
        }),
    );
    assert_eq!(pm_sup["shouldNotify"], false);
    assert_eq!(pm_sup["reason"], "active_surface_suppressed");

    let chat_sup = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 2,
            "privateMessages": 4,
            "chatUnread": 2,
            "appInForeground": true,
            "activeSurface": "messages_chat",
            "nowMs": 460_000,
            "latestNotificationId": 701
        }),
    );
    assert_eq!(chat_sup["shouldNotify"], false);
    assert_eq!(chat_sup["reason"], "active_surface_suppressed");

    let disabled = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 3,
            "privateMessages": 4,
            "chatUnread": 2,
            "appInForeground": true,
            "activeSurface": "other",
            "enabled": false,
            "nowMs": 470_000,
            "latestNotificationId": 702
        }),
    );
    assert_eq!(disabled["shouldNotify"], false);
    assert_eq!(disabled["reason"], "disabled");

    // Logout (`owner=""`) clears state; same-account re-login with backlog silently reseeds
    let out = eval(
        scope,
        json!({
            "owner": "",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "nowMs": 480_000
        }),
    );
    assert_eq!(out["shouldNotify"], false);
    assert_eq!(out["reason"], "logged_out");

    let relogin = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 5,
            "privateMessages": 2,
            "chatUnread": 2,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 490_000,
            "latestNotificationId": 702
        }),
    );
    assert_eq!(relogin["shouldNotify"], false);
    assert_eq!(relogin["reason"], "baseline_seeded");

    // Explicit reset reseeds cleanly too
    reset(scope);
    let after_reset = eval(
        scope,
        json!({
            "owner": "dana",
            "notifications": 6,
            "privateMessages": 2,
            "chatUnread": 2,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 500_000,
            "latestNotificationId": 703
        }),
    );
    assert_eq!(after_reset["shouldNotify"], false);
    assert_eq!(after_reset["reason"], "baseline_seeded");
}

#[test]
fn bdd_reading_notifications_emits_badge_clear_and_slot_cancellation_directives() {
    let scope = "bdd_local_notify_badge_clear";
    reset(scope);

    // Given: user starts with 1 unread notification + 1 unread PM
    let boot = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 1,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 600_000,
            "latestNotificationId": 800
        }),
    );
    assert_eq!(boot["badgeCount"], 2);
    assert_eq!(boot["clearAllDelivered"], false);
    assert_eq!(boot["clearDeliveredSlots"], json!(["chat"]));

    // When: user opens Messages -> Notifications tab in foreground (before unread even finishes draining)
    let viewing = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 1,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "messages_notifications",
            "nowMs": 605_000,
            "latestNotificationId": 800
        }),
    );
    assert_eq!(viewing["shouldNotify"], false);
    assert_eq!(viewing["badgeCount"], 2);
    assert_eq!(viewing["clearAllDelivered"], false);
    // "chat" was already cleared at boot, so only the newly viewed "notifications" slot clears here.
    assert_eq!(viewing["clearDeliveredSlots"], json!(["notifications"]));

    // When: user finishes reading all notifications AND PM -> total unread drops to 0
    let all_read = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "messages_pm",
            "nowMs": 610_000,
            "latestNotificationId": 0
        }),
    );
    assert_eq!(all_read["shouldNotify"], false);
    assert_eq!(all_read["badgeCount"], 0);
    assert_eq!(all_read["clearAllDelivered"], true);
    assert_eq!(all_read["clearDeliveredSlots"], json!(["notifications", "pm", "chat"]));

    // Logout also forces badgeCount = 0 + clearAllDelivered = true
    let logged_out = eval(
        scope,
        json!({
            "owner": "",
            "notifications": 3,
            "privateMessages": 0,
            "chatUnread": 0,
            "nowMs": 620_000
        }),
    );
    assert_eq!(logged_out["badgeCount"], 0);
    assert_eq!(logged_out["clearAllDelivered"], true);
}

#[test]
fn bdd_live_push_same_count_replacement_alerts_even_before_cold_list_open() {
    let scope = "bdd_local_notify_live_push_replace";
    reset(scope);

    // Given: cold start with 1 pre-existing unread notification, user never opened Notifications list (`latestNotificationId = 0`)
    let cold = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": false,
            "activeSurface": "other",
            "nowMs": 700_000,
            "latestNotificationId": 0
        }),
    );
    assert_eq!(cold["shouldNotify"], false);
    assert_eq!(cold["reason"], "baseline_seeded");

    // When: a real-time MessageBus push arrives carrying a fresh unread notification id=905 while count stays 1 (1->1 replacement)
    let pushed = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": false,
            "activeSurface": "other",
            "nowMs": 710_000,
            "latestNotificationId": 905,
            "latestActor": "alice",
            "latestTitle": "实时推送标题",
            "fromLivePush": true
        }),
    );

    // Then: MUST emit rich notification with actor & title even though list cache was never opened on cold start
    assert_eq!(pushed["shouldNotify"], true);
    assert_eq!(pushed["routeTab"], "notifications");
    assert_eq!(pushed["badgeCount"], 1);
    assert_eq!(pushed["body"], "@alice · 实时推送标题");

    // Duplicate delivery of the same pushed id=905 MUST NOT double-notify
    let dup = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": false,
            "activeSurface": "other",
            "nowMs": 720_000,
            "latestNotificationId": 905,
            "latestActor": "alice",
            "latestTitle": "实时推送标题",
            "fromLivePush": true
        }),
    );
    assert_eq!(dup["shouldNotify"], false);
    assert_eq!(dup["reason"], "no_increase");
}

#[test]
fn bdd_idle_zero_unread_and_repeated_tab_switches_never_spam_os_clear_directives() {
    let scope = "bdd_local_notify_no_redundant_clear";
    reset(scope);

    // Given: cold start with 0 unread across all channels -> clears stale banners ONCE
    let boot = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 800_000
        }),
    );
    assert_eq!(boot["badgeCount"], 0);
    assert_eq!(boot["clearAllDelivered"], true);

    // When: user switches menus/tabs repeatedly while still having 0 unread
    for (idx, surface) in [
        "other",
        "messages_notifications",
        "messages_pm",
        "messages_chat",
        "other",
    ]
    .iter()
    .enumerate()
    {
        let switch = eval(
            scope,
            json!({
                "owner": "jedilus",
                "notifications": 0,
                "privateMessages": 0,
                "chatUnread": 0,
                "appInForeground": true,
                "activeSurface": surface,
                "nowMs": 805_000 + (idx as i64) * 2_000
            }),
        );
        // Then: MUST NOT re-emit OS clear directives on idle menu switches
        assert_eq!(switch["clearAllDelivered"], false, "idle switch {idx} ({surface}) must not re-clear all");
        assert_eq!(switch["clearDeliveredSlots"], json!([]), "idle switch {idx} ({surface}) must not re-clear slots");
    }

    // When: a new notification arrives (0 -> 1) and is then read (1 -> 0)
    let arrived = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 1,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 820_000,
            "latestNotificationId": 950,
            "latestActor": "neo",
            "latestTitle": "新消息"
        }),
    );
    assert_eq!(arrived["shouldNotify"], true);
    assert_eq!(arrived["clearAllDelivered"], false);

    let cleared_once = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "messages_notifications",
            "nowMs": 826_000
        }),
    );
    assert_eq!(cleared_once["clearAllDelivered"], true);
    assert_eq!(cleared_once["clearDeliveredSlots"], json!(["notifications", "pm", "chat"]));

    // Subsequent tab switch after reading -> silent (no redundant OS clear)
    let after_read_switch = eval(
        scope,
        json!({
            "owner": "jedilus",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "appInForeground": true,
            "activeSurface": "other",
            "nowMs": 828_000
        }),
    );
    assert_eq!(after_read_switch["clearAllDelivered"], false);
    assert_eq!(after_read_switch["clearDeliveredSlots"], json!([]));

    // Logout clears once; repeated guest evaluations must NOT spam clears
    let logout = eval(
        scope,
        json!({
            "owner": "",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "nowMs": 830_000
        }),
    );
    assert_eq!(logout["clearAllDelivered"], true);

    let guest_repeat = eval(
        scope,
        json!({
            "owner": "",
            "notifications": 0,
            "privateMessages": 0,
            "chatUnread": 0,
            "nowMs": 832_000
        }),
    );
    assert_eq!(guest_repeat["clearAllDelivered"], false);
    assert_eq!(guest_repeat["clearDeliveredSlots"], json!([]));
}
