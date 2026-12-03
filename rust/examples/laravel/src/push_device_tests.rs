use super::*;
use inertiaui_notifications_core::push::{DEVICE_COOKIE, PushConfig, Vapid};
use inertiaui_notifications_core::{NotificationCenter, Recipient};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use serde_json::json;

#[tokio::test]
async fn push_device_follows_successful_session_changes_and_preserves_the_response()
-> laravel::Result<()> {
    async fn logout_redirect(auth: Auth<User>, device: PushDevice) -> laravel::Result<Response> {
        auth.logout().await?;
        device
            .after_logout(Redirect::to("/").with_cookie(("theme", "dark")))
            .await
    }

    let (public, private) = Vapid::generate_keys()?;
    let push = PushConfig::new(&public, &private, "mailto:push@acme.test")?;
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect(":memory:")
        .await?;
    let center = NotificationCenter::new(pool).with_push(push, &[19; 32])?;
    let devices = center.push.clone().unwrap();
    let app = configure(Notifications::new(center))
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes.post("/test-logout-redirect", logout_redirect);
            });
        })
        .create();
    app.command("migrate").await.assert_successful();
    let alice = json!({"email":"alice@example.test","password":"demo-password"});
    let bob = json!({"email":"bob@example.test","password":"demo-password"});
    for account in [&alice, &bob] {
        app.post("/register").json(account).await.assert_status(201);
    }
    let login = app.post("/login").json(&alice).await;
    login
        .assert_no_content()
        .assert_cookie_missing(DEVICE_COOKIE);
    let subscribe = "/_inertia-notifications/push/subscribe";
    let browser = json!({
        "endpoint": "https://fcm.googleapis.com/shared",
        "keys": {
            "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            "auth": "BTBZMqHH6r4Tts7J_aSIgg"
        }
    });
    let device = app
        .post(subscribe)
        .with_cookies_from(&login)
        .json(&browser)
        .await;
    device.assert_ok().assert_json_path("subscribed", true);
    let first = Recipient::new(User::META.morph, 1).owner();
    let second = Recipient::new(User::META.morph, 2).owner();
    assert_eq!(devices.devices(&first, None).await?.len(), 1);

    app.post("/login")
        .with_cookies_from(&device)
        .json(json!({"email":"bob@example.test","password":"incorrect-password"}))
        .await
        .assert_status(422)
        .assert_cookie_missing(DEVICE_COOKIE);
    let same_user = app
        .post("/login")
        .with_cookies_from(&device)
        .json(&alice)
        .await;
    same_user
        .assert_no_content()
        .assert_cookie_missing(DEVICE_COOKIE);
    assert_eq!(devices.devices(&first, None).await?.len(), 1);

    let switched = app
        .post("/login")
        .with_cookies_from(&device)
        .with_cookies_from(&same_user)
        .json(&bob)
        .await;
    switched
        .assert_no_content()
        .assert_cookie_expired(DEVICE_COOKIE);
    assert!(devices.devices(&first, None).await?.is_empty());
    let new_device = app
        .post(subscribe)
        .with_cookies_from(&switched)
        .json(&browser)
        .await;
    new_device.assert_ok();
    assert_eq!(devices.devices(&second, None).await?.len(), 1);

    app.post("/test-logout-redirect")
        .with_cookies_from(&new_device)
        .await
        .assert_redirect_to("/")
        .assert_cookie("theme", "dark")
        .assert_cookie_expired(DEVICE_COOKIE);
    assert!(devices.devices(&second, None).await?.is_empty());
    Ok(())
}
