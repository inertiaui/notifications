use std::sync::Arc;

use inertiaui_notifications_core::{
    NotificationCenter, Recipient, Throttle,
    announcement::Announcement,
    inbox::{Actor, DeliveryFlags, InboxMessage, InboxScope, ListOptions, Mutation},
    store::InboxStore,
};
use jiff::Timestamp;
use serde_json::{Value, json};
use sqlx::sqlite::SqlitePoolOptions;

async fn store() -> InboxStore {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let inbox = InboxStore::new(pool);
    inbox.migrate().await.unwrap();
    inbox
}

#[tokio::test]
async fn inbox_retries_collapse_and_replacements_preserve_delivery_identity() {
    let inbox = store().await;
    let scope = InboxScope::new("one");
    let grouped = InboxMessage::new(":actors commented")
        .group("pr")
        .collapse(60);
    let first = grouped.clone().actor(Actor::named("Anne"));
    let second = grouped.clone().actor(Actor::named("Bob"));
    inbox.record("one", "1", "comment", &first).await.unwrap();
    inbox.mutate(&scope, "1", Mutation::Read).await.unwrap();
    let row = inbox.record("one", "2", "comment", &second).await.unwrap();
    assert_eq!(row.item["id"], "1");
    assert_eq!(row.item["title"], "Bob and Anne commented");
    assert_eq!(row.item["total"], 2);
    assert!(row.item["readAt"].is_null());
    let retry = inbox.record("one", "2", "comment", &second).await.unwrap();
    assert!(!retry.changed);
    assert_eq!(inbox.lookup("one", "2").await.unwrap().unwrap().row_id, "1");
    inbox.mutate(&scope, "1", Mutation::Archive).await.unwrap();
    assert_eq!(
        inbox
            .record("one", "3", "comment", &first)
            .await
            .unwrap()
            .item["id"],
        "3"
    );
    let keyed = InboxMessage::new("paid").key("invoice").once("paid-1");
    let replacement = InboxMessage::new("refunded")
        .key("invoice")
        .once("refund-1");
    inbox.record("one", "4", "invoice", &keyed).await.unwrap();
    inbox.mutate(&scope, "4", Mutation::Archive).await.unwrap();
    let row = inbox
        .record("one", "5", "refund", &replacement)
        .await
        .unwrap();
    assert!(row.item["archivedAt"].is_null());
    assert_eq!(row.item["type"], "refund");
    assert_eq!(row.item["total"], 1);
    assert!(inbox.lookup("one", "4").await.unwrap().unwrap().superseded);
    assert!(!inbox.lookup("one", "5").await.unwrap().unwrap().superseded);
    assert!(
        !inbox
            .record("one", "6", "retry", &keyed)
            .await
            .unwrap()
            .changed
    );
    assert!(inbox.lookup("two", "4").await.unwrap().is_none());
    assert!(inbox.find_notification("one", "5").await.unwrap().is_none());
    let updated = InboxMessage::new("new content").group("different");
    assert_eq!(
        inbox
            .update_by_key(None, "invoice", &updated)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        inbox
            .lookup("one", "5")
            .await
            .unwrap()
            .unwrap()
            .message
            .title,
        "new content"
    );
    inbox.record("two", "7", "invoice", &keyed).await.unwrap();
    assert_eq!(
        inbox.retract_by_key(Some("one"), "invoice").await.unwrap(),
        1
    );
    assert!(inbox.lookup("one", "5").await.unwrap().is_none());
    assert!(inbox.lookup("two", "7").await.unwrap().is_some());
}

#[test]
fn inbox_text_replaces_booleans_and_null_as_laravel_does() {
    let replacements = json!({"name": "anne", "on": true, "off": false, "none": null});
    assert_eq!(
        InboxScope::new("one").text(
            ":Name [:on] [:off] [:none]",
            replacements.as_object().unwrap()
        ),
        "Anne [1] [] []"
    );
}

#[tokio::test]
async fn retracting_by_id_deletes_only_the_owners_notification() {
    let inbox = store().await;
    let message = InboxMessage::new("Invoice paid");
    inbox.record("one", "7", "invoice", &message).await.unwrap();
    inbox.record("two", "7", "invoice", &message).await.unwrap();

    assert!(!inbox.retract("three", "7").await.unwrap());
    assert!(inbox.retract("one", "7").await.unwrap());
    assert!(inbox.find_notification("one", "7").await.unwrap().is_none());
    assert!(inbox.find_notification("two", "7").await.unwrap().is_some());
}

#[tokio::test]
async fn announcements_reject_options_that_only_apply_to_one_recipient() {
    let inbox = store().await;
    let message = InboxMessage::new("Maintenance tonight").group("ops");
    for rejected in [
        message.clone().key("maintenance"),
        message.clone().once("maintenance"),
        message.clone().collapse(60),
        message.clone().mention(),
        message.clone().push(),
        message
            .clone()
            .unless_read_within(30, vec!["mail".into()])
            .unwrap(),
    ] {
        assert!(Announcement::new(rejected).publish(&inbox).await.is_err());
    }
    let id = Announcement::new(message).publish(&inbox).await.unwrap();
    let stored: Vec<String> = sqlx::query_scalar("SELECT id FROM iun_items")
        .fetch_all(&inbox.pool)
        .await
        .unwrap();
    assert_eq!(stored, [id]);
}

#[tokio::test]
async fn inbox_scope_pagination_translation_counts_and_filters() {
    let inbox = store().await;
    let center = NotificationCenter::new(inbox.pool.clone());
    center.preferences.migrate().await.unwrap();
    let mut recipient = Recipient::new("user", 1);
    recipient.context = Some("acme".into());
    recipient.audiences.push("staff".into());
    recipient.translate = Arc::new(|key| {
        if key == "welcome" {
            "Hi :name".into()
        } else {
            key.into()
        }
    });
    let mut scope = center.scope(&recipient).await.unwrap();
    let mut personal = InboxMessage::new("welcome")
        .title_param("name", "Tina")
        .category("social");
    personal.meta.insert("votes".into(), json!(1));
    for (id, m) in [
        ("a", personal.clone()),
        ("b", personal.clone().context("acme")),
        ("c", personal.clone().context("other")),
    ] {
        inbox
            .import(&scope.owner, id, "msg", &m, 50, None)
            .await
            .unwrap();
    }
    let staff = Announcement::new(InboxMessage::new("notice").category("news").context("acme"))
        .audience("staff")
        .publish(&inbox)
        .await
        .unwrap();
    let restricted = Announcement::new(InboxMessage::new("secret"))
        .audience("owners")
        .publish(&inbox)
        .await
        .unwrap();
    let expired = Announcement::new(InboxMessage::new("expired"))
        .expires_at(1)
        .publish(&inbox)
        .await
        .unwrap();
    let counts = center.counts_for(&recipient).await.unwrap();
    assert_eq!(counts.unread, 3);
    assert_eq!(counts.unseen, 1); // Imports are already seen.
    assert_eq!(counts.categories["social"], 2);
    assert_eq!(counts.categories["news"], 1);
    assert_eq!(counts.latest_ids, [staff.as_str()]);
    let mut opts = ListOptions {
        per_page: 1,
        ..Default::default()
    };
    let mut ids = Vec::new();
    loop {
        let page = inbox.page(&scope, &opts).await.unwrap();
        ids.push(page["items"][0]["id"].clone());
        opts.cursor = page["nextCursor"].as_str().map(str::to_owned);
        if opts.cursor.is_none() {
            break;
        }
    }
    assert_eq!(ids, vec![json!(staff), json!("b"), json!("a")]);
    let mut backward = ListOptions {
        per_page: 1,
        ..Default::default()
    };
    let first = inbox.paginate(&scope, &backward).await.unwrap();
    backward.cursor = first.next_cursor;
    let second = inbox.paginate(&scope, &backward).await.unwrap();
    backward.cursor = second.next_cursor;
    let last = inbox.paginate(&scope, &backward).await.unwrap();
    assert!(last.next_cursor.is_none());
    backward.cursor = last.previous_cursor;
    let prior = inbox.paginate(&scope, &backward).await.unwrap();
    assert_eq!(prior.items[0]["id"], second.items[0]["id"]);
    backward.cursor = prior.previous_cursor;
    let top = inbox.paginate(&scope, &backward).await.unwrap();
    assert!(top.previous_cursor.is_none());
    assert_eq!(top.items[0]["id"], first.items[0]["id"]);
    let filtered = ListOptions {
        category: Some("social".into()),
        tab_data: [("votes".into(), json!(1))].into_iter().collect(),
        ..Default::default()
    };
    let page = inbox.page(&scope, &filtered).await.unwrap();
    assert_eq!(page["items"][0]["title"], "Hi Tina");
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    assert!(inbox.find(&scope, "c").await.unwrap().is_some()); // Singular requests can open another context's personal row.
    assert!(
        inbox
            .find(&InboxScope::new("two"), "a")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        inbox
            .find(&InboxScope::new("two"), &staff)
            .await
            .unwrap()
            .is_none()
    );
    for id in [&expired, &restricted] {
        assert!(
            inbox
                .mutate(&scope, id, Mutation::Read)
                .await
                .unwrap()
                .is_none()
        );
    }
    let change = inbox
        .mutate(&scope, &staff, Mutation::Read)
        .await
        .unwrap()
        .unwrap();
    assert!(change["readAt"].is_string());
    let another_member = InboxScope {
        owner: "two".into(),
        ..scope.clone()
    };
    let other_item = inbox.find(&another_member, &staff).await.unwrap().unwrap();
    assert!(other_item["readAt"].is_null());
    assert_eq!(inbox.counts(&scope).await.unwrap().unread, 2);
    scope.disabled_categories.push("news".into());
    assert!(inbox.find(&scope, &staff).await.unwrap().is_none());
}

#[tokio::test]
async fn inbox_batch_and_bulk_apply_to_visible_rows_with_tie_breaks() {
    let inbox = store().await;
    let mut scope = InboxScope::new("me");
    scope.context = Some("team".into());
    let msg = InboxMessage::new("hi").group("room");
    for id in ["a", "b", "c"] {
        inbox.import("me", id, "msg", &msg, 50, None).await.unwrap();
    }
    inbox
        .import(
            "me",
            "d",
            "msg",
            &msg.clone().context("elsewhere"),
            49,
            None,
        )
        .await
        .unwrap();
    let ids = ["a".to_owned()];
    inbox
        .bulk(&scope, Mutation::Read, 50, Some(&ids), None, false)
        .await
        .unwrap();
    assert_eq!(inbox.summary(&scope).await.unwrap()["unread"], 2);
    inbox
        .bulk(&scope, Mutation::Archive, 50, None, None, true)
        .await
        .unwrap();
    let archived = inbox
        .page(
            &scope,
            &ListOptions {
                filter: "archived".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(archived["items"][0]["id"], "a");
    let seen = inbox
        .batch(&scope, &["b".into(), "d".into()], Mutation::Seen)
        .await
        .unwrap();
    assert_eq!(seen["ids"], json!(["b"]));
    inbox.mutate(&scope, "b", Mutation::Mute).await.unwrap();
    assert_eq!(
        inbox.find(&scope, "c").await.unwrap().unwrap()["muted"],
        true
    );
    let ann = Announcement::new(InboxMessage::new("everyone"))
        .publish(&inbox)
        .await
        .unwrap();
    let other = InboxScope::new("other");
    inbox.mutate(&scope, &ann, Mutation::Read).await.unwrap();
    assert!(inbox.find(&other, &ann).await.unwrap().unwrap()["readAt"].is_null());
    let delete = inbox
        .batch(&scope, &[ann.clone(), "c".into()], Mutation::Delete)
        .await
        .unwrap();
    assert_eq!(delete["ids"].as_array().unwrap().len(), 2);
    assert!(inbox.find(&scope, &ann).await.unwrap().is_none());
    assert!(inbox.find(&other, &ann).await.unwrap().is_some());
}

#[tokio::test]
async fn inbox_results_snooze_and_counting_the_throttle_once() {
    let inbox = store().await;
    let scope = InboxScope::new("me");
    let msg = InboxMessage::new("accept")
        .category("invitations")
        .action(json!({"label":"Accept","result":"Accepted :num",
        "translate":{"result":{"num":42}}}));
    let throttle = Throttle {
        limit: 1,
        seconds: 60,
    };
    let flags = DeliveryFlags::default();
    let (a, b) = tokio::join!(
        inbox.record_with_throttle("me", "a", "notice", &msg, flags, Some(&throttle)),
        inbox.record_with_throttle("me", "a", "notice", &msg, flags, Some(&throttle))
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_ne!(a.changed, b.changed);
    assert!(!a.throttled && !b.throttled);
    assert!(
        inbox
            .record_with_throttle("me", "b", "notice", &msg, flags, Some(&throttle))
            .await
            .unwrap()
            .throttled
    );
    assert_eq!(
        inbox
            .mutate(&scope, "a", Mutation::Complete(0))
            .await
            .unwrap()
            .unwrap()["result"],
        "Accepted 42"
    );
    inbox.set_result("me", "a", None).await.unwrap();
    assert_eq!(
        inbox.find(&scope, "a").await.unwrap().unwrap()["result"],
        Value::Null
    );
    inbox.mutate(&scope, "a", Mutation::Read).await.unwrap();
    let at = Timestamp::now().as_second() + 99;
    inbox
        .mutate(&scope, "a", Mutation::Snooze(at))
        .await
        .unwrap();
    let listed = |filter: &str| ListOptions {
        filter: filter.into(),
        ..ListOptions::default()
    };
    let ids = |page: inertiaui_notifications_core::inbox::InboxPage| {
        page.items
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert!(!ids(inbox.paginate(&scope, &listed("all")).await.unwrap()).contains(&"a".into()));
    assert_eq!(
        ids(inbox.paginate(&scope, &listed("snoozed")).await.unwrap()),
        ["a"]
    );
    assert_eq!(inbox.unsnooze_due(at).await.unwrap(), 1);
    assert_eq!(inbox.unsnooze_due(at).await.unwrap(), 0);
    let item = inbox.find(&scope, "a").await.unwrap().unwrap();
    assert!(item["readAt"].is_null() && item["snoozedUntil"].is_null() && item["seenAt"].is_null());
}

#[tokio::test]
async fn persistence_and_account_wide_updates_return_committed_snapshots() {
    use inertiaui_notifications_core::store::KeyChange;
    use sqlx::sqlite::SqliteConnectOptions;
    let file = std::env::temp_dir().join(format!("inertia-inbox-{}.sqlite", uuid::Uuid::new_v4()));
    let options = SqliteConnectOptions::new()
        .filename(&file)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options.clone())
        .await
        .unwrap();
    let inbox = InboxStore::new(pool);
    inbox.migrate().await.unwrap();
    let message = InboxMessage::new("invite")
        .key("invitation")
        .context("acme");
    let (a, b) = tokio::join!(
        inbox.record("a", "first", "event", &message),
        inbox.record("a", "first", "event", &message),
    );
    assert_ne!(a.unwrap().changed, b.unwrap().changed);
    inbox.record("b", "first", "event", &message).await.unwrap();
    inbox.pool.close().await;
    let pool = SqlitePoolOptions::new()
        .connect_with(options)
        .await
        .unwrap();
    let inbox = InboxStore::new(pool);
    assert!(
        !inbox
            .record("a", "first", "event", &message)
            .await
            .unwrap()
            .changed
    );
    let replacements = [("name".to_owned(), json!("Tina"))].into_iter().collect();
    let changed = inbox
        .change_by_key(
            None,
            "invitation",
            KeyChange::Result(Some(("signed", &replacements))),
        )
        .await
        .unwrap();
    assert_eq!(changed.len(), 2);
    for snapshot in &changed {
        let mut scope = InboxScope::new(&snapshot.owner);
        scope.translate = Arc::new(|key| {
            if key == "signed" {
                ":name signed".into()
            } else {
                key.into()
            }
        });
        assert_eq!(snapshot.localized(&scope).unwrap()["result"], "Tina signed");
        assert_eq!(snapshot.context.as_deref(), Some("acme"));
    }
    let reverted = inbox
        .set_result_by_key(Some("b"), "invitation", None)
        .await
        .unwrap();
    assert_eq!(reverted, 1);
    assert!(
        inbox
            .find_notification("b", "first")
            .await
            .unwrap()
            .unwrap()["result"]
            .is_null()
    );
    let retracted = inbox
        .change_by_key(Some("a"), "invitation", KeyChange::Retract)
        .await
        .unwrap();
    assert_eq!(retracted[0].item["id"], "first");
    assert!(inbox.lookup("a", "first").await.unwrap().is_none());
    assert!(inbox.lookup("b", "first").await.unwrap().is_some());
    inbox.pool.close().await;
    std::fs::remove_file(file).unwrap();
}

#[tokio::test]
async fn the_center_writes_inside_a_transaction_that_the_application_holds_open() {
    // Laravel's `refresh_database` runs each test on one connection, inside a transaction that it
    // never commits.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .after_connect(|connection, _| {
            Box::pin(async move {
                std::mem::forget(sqlx::Connection::begin(connection).await?);
                Ok(())
            })
        })
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let center = NotificationCenter::new(pool);
    center.migrate().await.unwrap();

    let recipient = Recipient::new("user", 1);
    center
        .deliver(
            &recipient,
            "1",
            "invoice-paid",
            &InboxMessage::new("Invoice paid"),
        )
        .await
        .unwrap();

    assert_eq!(center.counts_for(&recipient).await.unwrap().unread, 1);
}
