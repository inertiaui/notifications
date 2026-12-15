use super::*;
use inertiaui_notifications::inbox::Mutation;
use inertiaui_notifications::push::PushTransport;
use inertiaui_notifications::push::{PushFuture, PushRequest, PushResponse, PushService};
use std::sync::Arc;

/// A push service that accepts every push.
struct Accepting;

impl PushTransport for Accepting {
    fn post(&self, _: PushRequest) -> PushFuture<'_> {
        Box::pin(std::future::ready(Ok(PushResponse {
            status: 201,
            reason: None,
        })))
    }
}

/// The tables of a connection, by name.
async fn tables(app: &Application, connection: &str) -> laravel::Result<Vec<String>> {
    let mut names: Vec<String> = app
        .scope(async || db::connection(connection)?.schema().tables().await)
        .await?
        .into_iter()
        .map(|table| table.name)
        .collect();
    names.sort();
    Ok(names)
}

#[tokio::test]
async fn a_center_with_a_connection_keeps_its_tables_and_commands_off_the_default_connection()
-> laravel::Result<()> {
    let central = tempfile::tempdir()?;
    let url = format!(
        "sqlite://{}/central.sqlite?mode=rwc",
        central.path().display()
    );
    let (public, private) = Vapid::generate_keys()?;
    let push = PushConfig::new(&public, &private, "mailto:push@acme.test")?;
    let mut center = NotificationCenter::new().with_push(push.clone(), &[19; 32])?;
    center.push = Some(PushService::with_transport(push, Arc::new(Accepting)));
    center.config.connection = Some("central".into());
    // The default connection stands in for a tenant's database, which holds the users.
    let app = configure(Notifications::new(center))
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_config(move |config, _| {
            config
                .database
                .add_connection("central", ConnectionConfig::new(url));
        })
        .create();
    app.command("migrate").await.assert_successful();
    assert_eq!(tables(&app, "sqlite").await?, ["migrations", "users"]);
    let central_tables = tables(&app, "central").await?;
    assert!(
        central_tables.contains(&"iun_items".to_owned())
            && !central_tables.contains(&"migrations".to_owned()),
        "{central_tables:?}"
    );
    app.command("migrate")
        .await
        .assert_successful()
        .assert_error_output_contains("No pending migrations found.");

    let credentials = json!({"email":"central@example.test","password":"demo-password"});
    app.post("/register")
        .json(&credentials)
        .await
        .assert_status(201);
    let login = app.post("/login").json(&credentials).await;
    login.assert_no_content();
    let browser = json!({
        "endpoint": "https://fcm.googleapis.com/central",
        "keys": {"p256dh": public, "auth": "BTBZMqHH6r4Tts7J_aSIgg"}
    });
    app.post("/_inertia-notifications/push/subscribe")
        .with_cookies_from(&login)
        .json(&browser)
        .await
        .assert_ok()
        .assert_json_path("subscribed", true);
    app.scope(async || -> laravel::Result<()> {
        let center = laravel::resolve::<NotificationCenter>().await?;
        let user = Recipient::new(User::META.morph, 1);
        let deploy = InboxMessage::new("Deployed").push();
        center.deliver(&user, "deploy", "deploy", &deploy).await?;
        let scope = center.scope(&user).await?;
        let now = laravel::now().timestamp().as_second();
        center
            .inbox
            .mutate(&scope, "deploy", Mutation::Snooze(now))
            .await?;
        Ok(())
    })
    .await?;

    app.command("inertia-notifications:check-push")
        .await
        .assert_successful()
        .assert_output_contains("Devices 1 (0 on an older key, 0 expired)")
        .assert_output_contains("Queued pushes 1");
    app.command("inertia-notifications:send-pushes")
        .await
        .assert_successful()
        .assert_output_contains("1/1 devices accepted a push.");
    app.command_args(["inertia-notifications:test-push", User::META.morph, "1"])
        .await
        .assert_successful()
        .assert_output_contains("1/1 devices accepted a push.");
    app.command("inertia-notifications:unsnooze")
        .await
        .assert_successful()
        .assert_output_contains("Restored 1 snoozed notifications.");
    Ok(())
}
