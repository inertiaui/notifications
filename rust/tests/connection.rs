//! The `connection` option keeps the notification tables on a connection of their own, such as the
//! central database of a multi-tenant application, while `db::using_connection` makes a tenant's
//! database the default connection, as a tenancy middleware does for each request.

use std::future::ready;
use std::sync::{Arc, Mutex, mpsc};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use inertiaui_notifications::announcement::Announcement;
use inertiaui_notifications::digest::{DeliveryDecision, DigestBatch};
use inertiaui_notifications::inbox::{InboxMessage, Mutation};
use inertiaui_notifications::preferences::Category;
use inertiaui_notifications::push::{
    PushConfig, PushFuture, PushRequest, PushResponse, PushService, PushTransport,
    SubscribeRequest, SubscriptionKeys, Vapid,
};
use inertiaui_notifications::{
    CenterConfig, CenterError, DEFAULT_PREFIX, NotificationCenter, Recipient, router,
};
use jiff::Timestamp;
use laravel::Application;
use laravel::config::database::{ConnectionConfig, SqliteOptions};
use laravel::db::{self, col};
use serde_json::{Value, json};
use tower::ServiceExt;

/// An in-memory SQLite database on one connection, which keeps the database for the test.
fn memory() -> ConnectionConfig {
    let mut connection = ConnectionConfig::sqlite(SqliteOptions::new());
    connection.max_connections = 1;
    connection
}

/// An application whose notification tables stay on the tests' database, `notifications`, like the
/// central database of a multi-tenant application. `tenant` is a tenant's database without the
/// tables, which [`in_tenant`] makes the default connection.
fn application() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            let mut connection =
                std::env::var("TEST_DATABASE_URL").map_or_else(|_| memory(), ConnectionConfig::new);
            connection.max_connections = 1;
            config.database.default = "notifications".into();
            config.database.add_connection("notifications", connection);
            config.database.add_connection("tenant", memory());
            config.set(CenterConfig {
                connection: Some("notifications".into()),
                ..CenterConfig::default()
            });
        })
        .with_migrations(inertiaui_notifications::migrations())
        .refresh_database()
        .create()
}

/// An application whose migrator runs on a tenant's database, the default connection, while the
/// `connection` option names the central database.
fn tenant_migrator() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            config.database.default = "tenant".into();
            config.database.add_connection("tenant", memory());
            config.database.add_connection("central", memory());
            config.set(CenterConfig {
                connection: Some("central".into()),
                ..CenterConfig::default()
            });
        })
        .with_migrations(inertiaui_notifications::migrations())
        .refresh_database()
        .create()
}

/// A center with the application's configuration, as the provider builds it, and its recipient.
fn center() -> (NotificationCenter, Recipient) {
    let mut center = NotificationCenter::new();
    center.config = laravel::config().section::<CenterConfig>().clone();
    center.config.preferences.categories.insert(
        "comments".into(),
        Category {
            label: Some("Comments".into()),
            digest: true,
            ..Category::default()
        },
    );
    (center, Recipient::new("User", 42))
}

/// Run `callback` with the tenant's database as the default connection, as a tenancy middleware
/// runs a request, and return its value with the SQL that ran on the tenant's database. A query of
/// the crate fails there, since the database has no notification tables, and a transaction of the
/// crate that begins there leaves its writes on the other connection outside of it.
async fn in_tenant<T>(callback: impl AsyncFnOnce() -> T) -> (T, Vec<String>) {
    let tenant = Arc::new(Mutex::new(Vec::new()));
    db::listen({
        let tenant = tenant.clone();
        move |query| {
            if query.connection == "tenant" {
                tenant.lock().unwrap().push(query.sql.clone());
            }
        }
    });
    let value = db::using_connection("tenant", callback()).await;
    let sql = tenant.lock().unwrap().clone();
    (value, sql)
}

async fn update(center: &NotificationCenter, user: &Recipient, input: Value) {
    center
        .preferences
        .update(
            &user.owner(),
            &center.config.preferences,
            serde_json::from_value(input).unwrap(),
            Timestamp::now(),
        )
        .await
        .unwrap();
}

/// Send a JSON request to the inbox endpoints as `user`, and return the response's status and data.
async fn request(
    center: &NotificationCenter,
    user: &Recipient,
    method: &str,
    path: &str,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(format!("{DEFAULT_PREFIX}{path}"))
        .header(header::CONTENT_TYPE, "application/json")
        .extension(user.clone())
        .body(Body::empty())
        .unwrap();
    let response = router(center.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn tables(connection: &str) -> Vec<String> {
    let mut names: Vec<_> = db::connection(connection)
        .unwrap()
        .schema()
        .tables()
        .await
        .unwrap()
        .into_iter()
        .map(|table| table.name)
        .collect();
    names.sort();
    names
}

#[laravel::test(app = application)]
async fn the_preferences_and_mutes_saved_in_a_tenant_apply_to_the_notifications_sent_there() {
    let (center, user) = center();
    let reply = |thread: u32| {
        InboxMessage::new("Sophie replied")
            .category("comments")
            .group(format!("thread:{thread}"))
    };

    let (sent, tenant) = in_tenant(async || {
        update(
            &center,
            &user,
            json!({"preferences": {"comments": {"mail": false}}}),
        )
        .await;
        center
            .inbox
            .set_muted(&user.owner(), "thread:8", true)
            .await
            .unwrap();
        let mut sent = Vec::new();
        for thread in [7, 8] {
            let id = format!("reply-{thread}");
            let message = reply(thread);
            if center
                .deliver(&user, &id, "reply", &message)
                .await
                .unwrap()
                .is_some()
            {
                sent.push("inbox");
            }
            let mail = center
                .delivery_decision(&user, &id, "reply", &message, "mail", true)
                .await
                .unwrap();
            if mail == DeliveryDecision::Send {
                sent.push("mail");
            }
        }
        sent
    })
    .await;

    assert!(tenant.is_empty(), "{tenant:?}");
    assert_eq!(sent, ["inbox"]);
    let (_, page) = request(&center, &user, "GET", "").await;
    let groups: Vec<_> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["group"].clone())
        .collect();
    assert_eq!(groups, [json!("thread:7")]);
}

#[laravel::test(app = application)]
async fn the_inbox_lists_and_reads_the_notifications_and_announcements_of_a_tenant() {
    let (center, user) = center();
    center
        .deliver(
            &user,
            "reply",
            "reply",
            &InboxMessage::new("Sophie replied"),
        )
        .await
        .unwrap();

    let ((index, read, counts), tenant) = in_tenant(async || {
        let announcement = center
            .publish_announcement(&Announcement::new(InboxMessage::new(
                "Scheduled maintenance",
            )))
            .await
            .unwrap();
        let index = request(&center, &user, "GET", "").await;
        let read = request(&center, &user, "POST", &format!("/{announcement}/read")).await;
        (index, read, center.counts_for(&user).await.unwrap())
    })
    .await;

    assert!(tenant.is_empty(), "{tenant:?}");
    assert_eq!(index.0, StatusCode::OK, "{}", index.1);
    assert_eq!(index.1["items"].as_array().unwrap().len(), 2);
    assert_eq!(index.1["counts"]["unread"], 2);
    assert_eq!(read.0, StatusCode::OK, "{}", read.1);
    assert_eq!(read.1["counts"]["unread"], 1);
    assert_eq!(counts.unread, 1);
}

#[laravel::test(app = application)]
async fn the_mail_held_in_a_tenant_goes_out_in_the_digest_sent_outside_of_it() {
    let (center, user) = center();
    let comment = InboxMessage::new("Sophie commented on issue #42").category("comments");

    let (decision, tenant) = in_tenant(async || {
        update(
            &center,
            &user,
            json!({"frequencies": {"comments": "daily"}}),
        )
        .await;
        center
            .deliver(&user, "comment", "comment", &comment)
            .await
            .unwrap();
        center
            .delivery_decision(&user, "comment", "comment", &comment, "mail", true)
            .await
            .unwrap()
    })
    .await;

    assert!(tenant.is_empty(), "{tenant:?}");
    assert_eq!(decision, DeliveryDecision::Held);
    let due = Timestamp::from_second(Timestamp::now().as_second() + 2 * 86_400).unwrap();
    let mut sent = Vec::new();
    let report = center
        .digests
        .send_due(&center.config.preferences, &center.inbox, due, |batch| {
            sent.extend(batch.items.into_iter().map(|item| item.id));
            ready(Ok(()))
        })
        .await
        .unwrap();
    assert_eq!(report.recipients_sent, 1, "{:?}", report.failures);
    assert_eq!(sent, ["comment"]);
}

/// A push service that accepts every push and records the endpoints it received.
struct Recorder(Mutex<Vec<String>>);

impl PushTransport for Recorder {
    fn post(&self, request: PushRequest) -> PushFuture<'_> {
        self.0.lock().unwrap().push(request.endpoint.to_string());
        Box::pin(ready(Ok(PushResponse {
            status: 201,
            reason: None,
        })))
    }
}

#[laravel::test(app = application)]
async fn the_devices_subscribed_in_a_tenant_receive_the_pushes_sent_outside_of_it() {
    let (mut center, user) = center();
    let (public, private) = Vapid::generate_keys().unwrap();
    let config = PushConfig::new(&public, &private, "mailto:push@example.test").unwrap();
    let recorder = Arc::new(Recorder(Mutex::default()));
    let push = PushService::with_transport(config, recorder.clone());
    center.push = Some(push.clone());
    center.config.preferences.push_enabled = true;
    let browser = SubscribeRequest {
        endpoint: "https://fcm.googleapis.com/tenant".into(),
        expiration_time: None,
        refresh: false,
        keys: SubscriptionKeys {
            p256dh: public,
            auth: "AAAAAAAAAAAAAAAAAAAAAA".into(),
        },
    };

    let ((devices, diagnostics), tenant) = in_tenant(async || {
        let hash = push
            .subscribe(&user.owner(), None, browser, None)
            .await
            .unwrap();
        let deploy = InboxMessage::new("Deployed").push();
        center
            .deliver(&user, "deploy", "deploy", &deploy)
            .await
            .unwrap();
        let devices = push.devices(&user.owner(), hash.as_deref()).await.unwrap();
        (devices, push.diagnostics().await.unwrap())
    })
    .await;

    assert!(tenant.is_empty(), "{tenant:?}");
    assert_eq!(devices.len(), 1);
    assert!(devices[0].current);
    assert_eq!(diagnostics, (1, 0, 0, 1));
    let results = push.deliver_due(&center.inbox, 10).await.unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].delivered());
    assert_eq!(
        *recorder.0.lock().unwrap(),
        ["https://fcm.googleapis.com/tenant"]
    );
}

/// Give the tenant's database the application's users, with a user 42 who reads Dutch.
async fn users() {
    let tenant = db::connection("tenant").unwrap();
    tenant
        .schema()
        .create("users", |table| {
            table.id();
            table.string("locale");
        })
        .await
        .unwrap();
    tenant
        .table("users")
        .insert(db::values! { id: 42, locale: "nl" })
        .await
        .unwrap();
}

/// Load a recipient's locale from the application's users, on the default connection.
async fn locale(user: &Recipient) -> laravel::Result<Option<String>> {
    let id: i64 = user.id.parse().unwrap();
    db::table("users")
        .filter(col("id").eq(id))
        .value("locale")
        .await
}

/// Resolve the recipient of a broadcast with the locale of their user.
async fn with_locale(user: Recipient) -> Result<Option<Recipient>, CenterError> {
    let locale = locale(&user).await?;
    Ok(Some(Recipient { locale, ..user }))
}

/// Send a digest in the recipient's locale, which the mail transport loads from the users.
async fn mail(batch: DigestBatch) -> Result<(), String> {
    let user = Recipient::from_owner(&batch.owner).map_err(|error| error.to_string())?;
    match locale(&user).await {
        Ok(Some(locale)) if locale == "nl" => Ok(()),
        Ok(locale) => Err(format!("the digest has no locale: {locale:?}")),
        Err(error) => Err(error.to_string()),
    }
}

#[laravel::test(app = application)]
async fn the_application_loads_its_users_from_the_tenant_while_the_crate_stays_on_its_tables() {
    users().await;
    let (sender, broadcasts) = mpsc::channel();
    let (center, user) = center();
    let mut center = center.with_broadcaster(move |event| sender.send(event).unwrap());
    center.config.broadcast_changes = true;
    let comment = InboxMessage::new("Sophie commented").category("comments");
    update(
        &center,
        &user,
        json!({"frequencies": {"comments": "daily"}}),
    )
    .await;
    center
        .deliver(&user, "comment", "comment", &comment)
        .await
        .unwrap();
    let held = center
        .delivery_decision(&user, "comment", "comment", &comment, "mail", true)
        .await
        .unwrap();
    assert_eq!(held, DeliveryDecision::Held);
    let now = Timestamp::now().as_second();
    let scope = center.scope(&user).await.unwrap();
    center
        .inbox
        .mutate(&scope, "comment", Mutation::Snooze(now))
        .await
        .unwrap();
    let due = Timestamp::from_second(now + 2 * 86_400).unwrap();

    let ((restored, report), tenant) = in_tenant(async || {
        let restored = center
            .unsnooze_due_with(now, |user, _| with_locale(user))
            .await
            .unwrap();
        let report = center
            .digests
            .send_due(&center.config.preferences, &center.inbox, due, mail)
            .await
            .unwrap();
        (restored, report)
    })
    .await;

    assert_eq!(restored, 1);
    assert_eq!(broadcasts.try_recv().unwrap().channel, "User.42");
    assert_eq!(report.recipients_sent, 1, "{:?}", report.failures);
    assert!(!tenant.is_empty(), "the application loaded its users");
    assert!(tenant.iter().all(|sql| sql.contains("users")), "{tenant:?}");
}

#[laravel::test(app = application)]
async fn a_center_whose_connection_is_not_the_applications_fails_validation() {
    let (center, _) = center();
    assert!(center.validate().is_ok());

    let error = NotificationCenter::new().validate().unwrap_err();
    assert!(error.to_string().contains("connection"), "{error}");
}

#[laravel::test(app = tenant_migrator)]
async fn the_migrations_create_the_tables_on_the_configured_connection() {
    // The migrator keeps the migrations table on its own connection, the tenant's database here.
    assert_eq!(
        tables("central").await,
        [
            "inertia_notification_digests",
            "inertia_notification_preferences",
            "inertiaui_push_devices",
            "inertiaui_push_jobs",
            "iun_delivery_ids",
            "iun_items",
            "iun_locks",
            "iun_mutes",
            "iun_state",
            "iun_throttles",
        ]
    );
    assert_eq!(tables("tenant").await, ["migrations"]);
    assert!(
        db::connection("central")
            .unwrap()
            .table("iun_locks")
            .filter(col("name").eq("writes"))
            .exists()
            .await
            .unwrap()
    );
}
