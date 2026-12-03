use std::collections::BTreeMap;

use inertiaui_notifications_core::digest::{
    DeliveryDecision, DigestMessage, DigestQueue, next_digest,
};
use inertiaui_notifications_core::inbox::{InboxMessage, InboxScope, Mutation};
use inertiaui_notifications_core::preferences::{
    Category, Channel, Frequency, Group, PreferenceConfig, PreferenceStore, PreferenceUpdate,
    StoredPreferences,
};
use inertiaui_notifications_core::store::InboxStore;
use jiff::{Timestamp, tz::TimeZone};
use serde_json::{Value, json};
use sqlx::sqlite::SqlitePoolOptions;

fn time(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn config() -> PreferenceConfig {
    let mut cfg = PreferenceConfig::default();
    cfg.channels.insert(
        "sms".into(),
        Channel {
            global_switch: false,
            ..Channel::new("SMS", &["sms"])
        },
    );
    cfg.groups.insert("unused".into(), Group::default());
    cfg.categories.insert(
        "comments".into(),
        Category {
            digest: true,
            label: Some("Comments".into()),
            group: Some("activity".into()),
            ..Default::default()
        },
    );
    cfg.categories.insert(
        "security".into(),
        Category {
            locked: true,
            ..Default::default()
        },
    );
    cfg.categories.insert(
        "beta".into(),
        Category {
            opt_in: true,
            channels: Some(vec!["inbox".into()]),
            ..Default::default()
        },
    );
    cfg.notification_hours_enabled = true;
    cfg.pause_enabled = true;
    cfg.push_enabled = true;
    cfg
}

async fn stores() -> (PreferenceStore, DigestQueue, InboxStore) {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let preferences = PreferenceStore::new(pool.clone());
    let inbox = InboxStore::new(pool.clone());
    preferences.migrate().await.unwrap();
    inbox.migrate().await.unwrap();
    (preferences, DigestQueue::new(pool), inbox)
}

fn update(value: Value) -> PreferenceUpdate {
    serde_json::from_value(value).unwrap()
}

#[tokio::test]
async fn wire_preferences_follow_config_order_and_preserve_choices_under_global_switches() {
    let cfg = config();
    let now = time("2026-11-16T15:00:00Z");
    let (store, _, _) = stores().await;
    let input = update(
        json!({"channels":{"mail":false,"sms":false},"frequencies":{"comments":"daily","security":"weekly"},
        "preferences":{"comments":{"mail":true},"security":{"mail":false},"beta":{"inbox":true},"unknown":{"mail":false}}}),
    );
    let saved = store.update("one", &cfg, input, now).await.unwrap();
    let wire = saved.listing(&cfg);
    assert_eq!(
        wire["channels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["key"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["inbox", "mail", "sms", "push"]
    );
    assert_eq!(wire["categories"][0]["channels"]["mail"], true);
    assert_eq!(wire["categories"][0]["frequency"], "daily");
    assert_eq!(wire["categories"][1]["frequency"], Value::Null);
    assert_eq!(
        wire["groups"],
        json!([{"key":"activity","label":"activity","description":null}])
    );
    assert!(!saved.allows(&cfg, Some("comments"), "mail"));
    assert!(saved.allows(&cfg, Some("security"), "mail"));
    assert!(saved.allows(&cfg, Some("comments"), "sms"));
    assert!(saved.allows(&cfg, Some("unknown"), "mail"));
    assert!(saved.allows(&cfg, Some("beta"), "database"));
    assert!(
        store
            .get("two")
            .await
            .unwrap()
            .allows(&cfg, Some("comments"), "mail")
    );
}

#[tokio::test]
async fn valid_partial_hour_changes_merge_and_invalid_patches_roll_back_all_settings() {
    let (store, _, _) = stores().await;
    let mut cfg = config();
    cfg.days = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ]
    .map(|d| (d.to_string(), vec![]))
    .into();
    let now = time("2026-11-16T15:00:00Z");
    let a = update(
        json!({"timezone":"America/New_York","notificationHours":{"enabled":true,"days":{"monday":["22:00-02:00","09:00-12:00"]}}}),
    );
    let saved = store.update("one", &cfg, a, now).await.unwrap();
    assert_eq!(
        saved.listing(&cfg)["notificationHours"]["days"]["monday"],
        json!(["09:00-12:00", "22:00-02:00"])
    );
    assert!(saved.within_notification_hours(&cfg, time("2026-11-17T06:59:59Z")));
    assert!(!saved.within_notification_hours(&cfg, time("2026-11-17T07:00:00Z")));
    assert_eq!(
        saved
            .delivery_time(&cfg, time("2026-11-17T07:00:00Z"))
            .unwrap(),
        time("2026-11-23T14:00:00Z")
    );
    assert!(saved.silences(&cfg, Some("comments"), time("2026-11-17T07:00:00Z")));
    assert!(!saved.silences(&cfg, Some("security"), time("2026-11-17T07:00:00Z")));

    let b = update(json!({"notificationHours":{"days":{"wednesday":["00:00-00:00"]}}}));
    let saved = store.update("one", &cfg, b, now).await.unwrap();
    assert!(saved.within_notification_hours(&cfg, time("2026-11-18T05:00:00Z")));
    assert!(saved.within_notification_hours(&cfg, time("2026-11-19T04:59:59Z")));
    assert!(!saved.within_notification_hours(&cfg, time("2026-11-19T05:00:00Z")));

    let invalid = update(
        json!({"timezone":"Asia/Tokyo","notificationHours":{"days":{"monday":[],"wednesday":[]}}}),
    );
    assert!(store.update("one", &cfg, invalid, now).await.is_err());
    let invalid = update(json!({"notificationHours":{"days":{"wednesday":["28:05-30:00"]}}}));
    assert!(store.update("one", &cfg, invalid, now).await.is_err());
    assert_eq!(
        store.get("one").await.unwrap().timezone(&cfg),
        TimeZone::get("America/New_York").unwrap()
    );
}

#[tokio::test]
async fn calendar_honors_dst_local_hour_and_pause_boundary() {
    let (store, _, _) = stores().await;
    let mut cfg = config();
    cfg.days = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ]
    .map(|d| (d.to_string(), vec!["09:00-17:00".into()]))
    .into();
    let now = time("2026-03-28T20:00:00Z");
    let saved = store
        .update(
            "user",
            &cfg,
            update(json!({"timezone":"Europe/Amsterdam","notificationHours":{"enabled":true}})),
            now,
        )
        .await
        .unwrap();
    assert_eq!(
        saved.delivery_time(&cfg, now).unwrap(),
        time("2026-03-29T07:00:00Z")
    );
    let until = time("2026-03-29T16:30:00Z");
    let saved = store.pause("user", &cfg, until, now).await.unwrap();
    assert_eq!(
        saved.delivery_time(&cfg, now).unwrap(),
        time("2026-03-30T07:00:00Z")
    );
    assert!(saved.paused_until(&cfg, until).is_none());
    cfg.timezone = TimeZone::get("Asia/Kolkata").unwrap();
    assert_eq!(
        next_digest(
            &cfg,
            &StoredPreferences::default(),
            Frequency::Hourly,
            time("2026-11-16T04:45:00Z")
        )
        .unwrap(),
        time("2026-11-16T05:30:00Z")
    );
}

#[tokio::test]
async fn a_batch_that_fails_to_load_stays_queued_while_other_recipients_get_theirs() {
    let (store, queue, inbox) = stores().await;
    let cfg = config();
    let now = time("2026-11-16T09:00:00Z");
    let due = time("2026-11-17T08:00:00Z");
    for owner in ["anne", "bob"] {
        let input = update(json!({"frequencies":{"comments":"daily"}}));
        store.update(owner, &cfg, input, now).await.unwrap();
        let held = DigestMessage {
            id: format!("{owner}-comment"),
            kind: "Comment".into(),
            data: InboxMessage::new("New comment").category("comments").data(),
            unless_read: false,
            in_inbox: false,
        };
        queue
            .route(owner, &cfg, Some("comments"), "mail", Some(&held), now)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE inertia_notification_digests SET data='{' WHERE owner='anne'")
        .execute(&inbox.pool)
        .await
        .unwrap();

    let mut received = vec![];
    let result = queue
        .send_due(&cfg, &inbox, due, |batch| {
            received.push(batch.owner);
            async { Ok(()) }
        })
        .await
        .unwrap();
    assert_eq!(received, ["bob"]);
    assert_eq!(result.recipients_sent, 1);
    assert_eq!(result.failures.len(), 1);
    assert_eq!(result.failures[0].0, "anne");

    sqlx::query("UPDATE inertia_notification_digests SET data='{}' WHERE owner='anne'")
        .execute(&inbox.pool)
        .await
        .unwrap();
    let result = queue
        .send_due(&cfg, &inbox, due, |batch| {
            assert_eq!(batch.owner, "anne");
            async { Ok(()) }
        })
        .await
        .unwrap();
    assert_eq!(result.recipients_sent, 1);
}

#[tokio::test]
async fn digest_retries_failed_channels_and_rechecks_inbox_rows_and_preferences() {
    let (store, queue, inbox) = stores().await;
    let mut cfg = config();
    cfg.digest_channels.push("sms".into());
    let now = time("2026-11-16T09:00:00Z");
    let due = time("2026-11-17T08:00:00Z");
    let input = update(json!({"frequencies":{"comments":"daily"}}));
    store.update("user", &cfg, input, now).await.unwrap();
    for (id, unread, stored) in [
        ("sent", false, true),
        ("read", true, true),
        ("retracted", false, true),
        ("mail_only", false, false),
    ] {
        let msg = InboxMessage::new(id).category("comments");
        if stored {
            inbox.record("user", id, "Comment", &msg).await.unwrap();
        }
        let held = DigestMessage {
            id: id.into(),
            kind: "Comment".into(),
            data: msg.data(),
            unless_read: unread,
            in_inbox: stored,
        };
        // A queue retry with the same notification and channel is idempotent.
        for channel in ["mail", "sms", "mail"] {
            assert_eq!(
                queue
                    .route("user", &cfg, Some("comments"), channel, Some(&held), now)
                    .await
                    .unwrap(),
                DeliveryDecision::Held
            );
        }
    }
    let scope = InboxScope::new("user");
    inbox.mutate(&scope, "read", Mutation::Read).await.unwrap();
    inbox
        .mutate(&scope, "retracted", Mutation::Delete)
        .await
        .unwrap();
    let mut received = vec![];
    let result = queue
        .send_due(&cfg, &inbox, due, |batch| {
            let ids = batch
                .items
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>();
            assert_eq!(ids, ["sent", "mail_only"]);
            received.push(batch.channel.clone());
            async move {
                if batch.channel == "sms" {
                    Err("offline".to_owned())
                } else {
                    Ok(())
                }
            }
        })
        .await
        .unwrap();
    assert_eq!(received, ["mail", "sms"]);
    assert_eq!(result.recipients_sent, 1);
    assert_eq!(result.failures.len(), 1);
    let result = queue
        .send_due(&cfg, &inbox, due, |batch| async move {
            assert_eq!(batch.channel, "sms");
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(result.recipients_sent, 1);
    assert_eq!(
        queue
            .send_due(&cfg, &inbox, due, |_| async {
                panic!("duplicate dispatch")
            })
            .await
            .unwrap()
            .recipients_sent,
        0
    );
}

#[tokio::test]
async fn timezone_frequency_pause_and_resume_reschedule_existing_digests_atomically() {
    let (store, queue, inbox) = stores().await;
    let cfg = config();
    let now = time("2026-11-16T15:00:00Z");
    store
        .update(
            "user",
            &cfg,
            update(json!({"frequencies":{"comments":"daily"},"timezone":"America/New_York"})),
            now,
        )
        .await
        .unwrap();
    let held = DigestMessage {
        id: "id".into(),
        kind: "Comment".into(),
        data: json!({"title":"Hello"}),
        unless_read: false,
        in_inbox: false,
    };
    queue
        .route("user", &cfg, Some("comments"), "mail", Some(&held), now)
        .await
        .unwrap();
    let change = PreferenceUpdate {
        frequencies: BTreeMap::from([("comments".into(), Frequency::Instant)]),
        ..Default::default()
    };
    store.update("user", &cfg, change, now).await.unwrap();
    store
        .pause("user", &cfg, time("2026-11-20T09:00:00Z"), now)
        .await
        .unwrap();
    assert_eq!(
        queue
            .send_due(&cfg, &inbox, now, |_| async { panic!("still paused") })
            .await
            .unwrap()
            .recipients_sent,
        0
    );
    store.resume("user", &cfg, now).await.unwrap();
    assert_eq!(
        queue
            .send_due(&cfg, &inbox, now, |batch| async move {
                assert_eq!(batch.items[0].data["title"], "Hello");
                Ok(())
            })
            .await
            .unwrap()
            .recipients_sent,
        1
    );
}

#[test]
fn digest_mail_uses_current_titles_translations_absolute_links_and_escaped_markup() {
    use inertiaui_notifications_core::digest::{DigestBatch, DigestItem, DigestMailOptions};
    let now = time("2026-11-17T13:00:00Z");
    let item = |id: &str, category: &str, title: &str| DigestItem {
        id: id.into(),
        kind: "Comment".into(),
        category: category.into(),
        channel: "mail".into(),
        data: json!({"title":title,"body":"Looks <great>","url":"/issues/42","translate":{"title":{"id":42}}}),
        collapsed: Some(
            json!({"actor_keys":["one","two"],"actors":[{"name":"Sam"},{"name":"Bo"}]}),
        ),
        created_at: time("2026-11-16T15:00:00Z"),
    };
    let batch = DigestBatch {
        owner: "owner".into(),
        channel: "mail".into(),
        items: vec![
            item("report", "reports", "Release"),
            item("comment", "comments", ":actors replied to #:id"),
        ],
    };
    let origin = "https://example.test/".parse().unwrap();
    let mail = batch.mail(
        &config(),
        &StoredPreferences::default(),
        &InboxScope::new("owner"),
        &DigestMailOptions {
            app_name: "Example",
            origin: &origin,
            inbox_url: Some("/inbox"),
            preferences_url: Some("/prefs"),
        },
        now,
    );
    assert_eq!(mail.subject, "You have 2 new notifications");
    assert!(mail.text.contains("1 in Comments and 1 in reports."));
    assert!(
        mail.text
            .contains("Sam and Bo replied to #42 (Mon 3:00 PM)")
    );
    assert!(
        mail.text
            .contains("View all notifications: https://example.test/inbox")
    );
    assert!(mail.html.contains("Looks &lt;great&gt;"));

    let mut script = item("script", "reports", "Release");
    script.data["url"] = json!("javascript:alert(1)");
    let mail = DigestBatch {
        items: vec![script],
        ..batch
    }
    .mail(
        &config(),
        &StoredPreferences::default(),
        &InboxScope::new("owner"),
        &DigestMailOptions {
            app_name: "Example",
            origin: &origin,
            inbox_url: Some("/inbox"),
            preferences_url: Some("/prefs"),
        },
        now,
    );
    assert!(mail.text.contains("Release"));
    assert!(!mail.html.contains("javascript:") && !mail.text.contains("javascript:"));
}

#[tokio::test]
async fn validation_and_post_commit_events_describe_only_changed_choices() {
    use inertiaui_notifications_core::preferences::PreferenceEvent;
    use std::sync::{Arc, Mutex};
    let (store, _, _) = stores().await;
    let mut cfg = config();
    cfg.pause_presets = vec![
        json!("tomorrow"),
        json!(45),
        json!("90"),
        json!(0),
        json!(-15),
        json!("later"),
        json!(1.5),
        json!(45),
    ];
    assert_eq!(
        cfg.pause_presets(),
        json!(["tomorrow", 45, 90]).as_array().unwrap().clone()
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let record = events.clone();
    let store = store.with_events(move |e| record.lock().unwrap().push(e));
    let now = time("2026-11-17T13:00:00Z");
    let patch = PreferenceUpdate::default()
        .category_channel("comments", "mail", false)
        .category_channel("comments", "inbox", false)
        .category_channel("security", "inbox", false)
        .global_channel("mail", false);
    for _ in 0..2 {
        store
            .update("user", &cfg, patch.clone(), now)
            .await
            .unwrap();
    }
    let saved = store.get("user").await.unwrap().listing(&cfg);
    let invalid = update(json!({"notificationHours":{"days":{"bad":[]}}}))
        .category_channel("comments", "inbox", true)
        .global_channel("mail", true);
    assert!(store.update("user", &cfg, invalid, now).await.is_err());
    assert_eq!(store.get("user").await.unwrap().listing(&cfg), saved);
    let events = events.lock().unwrap();
    assert_eq!(events.len(), 1);
    let PreferenceEvent::Changed {
        categories,
        channels,
        ..
    } = &events[0]
    else {
        panic!("expected change event")
    };
    assert_eq!(
        categories["comments"],
        BTreeMap::from([("inbox".into(), false), ("mail".into(), false)])
    );
    assert!(!categories.contains_key("security"));
    assert_eq!(channels, &BTreeMap::from([("mail".into(), false)]));
}

#[tokio::test]
async fn response_matches_the_shared_php_and_javascript_fixture() {
    let (store, _, _) = stores().await;
    let mut cfg = PreferenceConfig {
        frequencies: vec![Frequency::Daily, Frequency::Weekly],
        notification_hours_enabled: true,
        ..Default::default()
    };
    cfg.channels
        .insert("devices".into(), Channel::new("On your devices", &["push"]));
    cfg.groups.insert(
        "account".into(),
        Group {
            label: Some("Account".into()),
            description: Some("Your payments and sign-ins.".into()),
        },
    );
    cfg.categories.insert(
        "billing".into(),
        Category {
            label: Some("Billing".into()),
            description: Some("Invoices and payments.".into()),
            group: Some("account".into()),
            digest: true,
            ..Default::default()
        },
    );
    cfg.categories.insert(
        "comments".into(),
        Category {
            label: Some("Comments".into()),
            channels: Some(vec!["inbox".into()]),
            ..Default::default()
        },
    );
    cfg.categories.insert(
        "security".into(),
        Category {
            label: Some("Security".into()),
            locked: true,
            group: Some("account".into()),
            ..Default::default()
        },
    );
    let inputs = update(
        json!({"preferences":{"billing":{"devices":false}},"channels":{"mail":false},"frequencies":{"billing":"daily"},
        "notificationHours":{"enabled":true,"days":{"monday":["09:00-12:00","13:00-17:00"],"saturday":[],"sunday":[]}}}),
    );
    let saved = store
        .update("user", &cfg, inputs, time("2026-03-28T20:00:00Z"))
        .await
        .unwrap();
    let fixture: Value =
        serde_json::from_str(include_str!("../../tests/Fixtures/preferences.json")).unwrap();
    assert_eq!(saved.listing(&cfg), fixture);
}

#[tokio::test]
async fn scoped_preferences_use_recipient_config_translations_and_clock() {
    use inertiaui_notifications_core::{NotificationCenter, Recipient};
    use jiff::SignedDuration;
    use std::sync::Arc;
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let mut center = NotificationCenter::new(pool);
    center.config.preferences = config();
    center.migrate().await.unwrap();

    let mut recipient = Recipient::new("User", 42);
    recipient.translate = Arc::new(|text| format!("translated {text}"));
    let now = time("2026-03-28T12:00:00Z");
    let prefs = center.preferences_for(&recipient).at(now);
    let change =
        update(json!({"preferences":{"comments":{"mail":false}},"timezone":"Europe/Amsterdam"}));
    let saved = prefs.update(change).await.unwrap();
    assert!(!saved.allows("comments", "mail"));
    assert!(saved.allows("security", "mail"));
    assert_eq!(
        saved.listing()["categories"][0]["label"],
        "translated Comments"
    );
    assert_eq!(saved.timezone(), TimeZone::get("Europe/Amsterdam").unwrap());
    assert_eq!(saved.frequency("comments"), Frequency::Instant);
    assert!(saved.within_notification_hours());
    assert!(!saved.notification_hours().enabled);
    assert_eq!(saved.next_delivery().unwrap(), now);
    assert!(saved.channel_enabled("mail"));

    let switches = update(json!({"channels":{"mail":false,"push":false,"sms":false}}));
    let saved = prefs.update(switches).await.unwrap();
    assert!(!saved.channel_enabled("mail"));
    assert!(!saved.channel_enabled("push"));
    assert!(saved.channel_enabled("sms"));
    assert!(saved.channel_enabled("unknown"));
    assert!(saved.allows("security", "mail"));

    let until = time("2026-03-28T14:00:00Z");
    let paused = prefs
        .pause_for(SignedDuration::from_hours(2))
        .await
        .unwrap();
    assert_eq!(paused.paused_until(), Some(until));
    assert_eq!(paused.next_delivery().unwrap(), until);
    assert!(
        prefs
            .at(until)
            .get()
            .await
            .unwrap()
            .paused_until()
            .is_none()
    );
    assert!(prefs.pause_until(now).await.is_err());
    assert!(prefs.resume().await.unwrap().paused_until().is_none());
    assert_eq!(
        prefs.pause_until(until).await.unwrap().paused_until(),
        Some(until)
    );

    let other = Recipient::new("Team", 42);
    let other_prefs = center.preferences_for(&other).at(now).get().await.unwrap();
    assert!(other_prefs.allows("comments", "mail"));
    assert!(other_prefs.paused_until().is_none());

    let live_pause = center
        .preferences_for(&other)
        .pause_for(SignedDuration::from_hours(1))
        .await
        .unwrap();
    assert!(
        live_pause
            .paused_until()
            .is_some_and(|t| t > Timestamp::now())
    );
}

#[tokio::test]
async fn global_switches_follow_the_current_channel_configuration() {
    use inertiaui_notifications_core::{NotificationCenter, Recipient};

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let mut center = NotificationCenter::new(pool);
    center.config.preferences = config();
    center.migrate().await.unwrap();
    let recipient = Recipient::new("User", 42);
    center
        .preferences_for(&recipient)
        .update(update(json!({"channels":{"mail":false,"push":false}})))
        .await
        .unwrap();

    center.config.preferences.channels.shift_remove("mail");
    center.config.preferences.push_enabled = false;
    let saved = center.preferences_for(&recipient).get().await.unwrap();
    assert!(saved.channel_enabled("mail"));
    assert!(saved.channel_enabled("push"));
}
