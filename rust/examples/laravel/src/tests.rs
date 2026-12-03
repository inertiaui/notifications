use super::*;
use axum::http::header;
use inertiaui_notifications_core::push::DEVICE_COOKIE;
use inertiaui_notifications_core::push::{PushConfig, Vapid};
use inertiaui_notifications_core::{NotificationCenter, Recipient};
use laravel::config::broadcasting::Reverb;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use serde_json::{Value, json};

#[tokio::test]
async fn session_inbox_partial_reload_scroll_and_redirect_flash() {
    let database = tempfile::tempdir().unwrap();
    let app = configure(Notifications::sqlite())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env(
            "DATABASE_URL",
            format!("sqlite://{}/app.sqlite?mode=rwc", database.path().display()),
        )
        .with_config(|config, _| {
            config.section_mut::<CenterConfig>().per_page = 1;
            config.broadcasting.default = "reverb".into();
            config
                .broadcasting
                .add_connection("reverb", Reverb::new("demo", "key", "secret"));
        })
        .create();
    app.command("migrate").await.assert_successful();
    app.command("inertia-notifications:unsnooze")
        .await
        .assert_successful()
        .assert_output_contains("Restored 0");
    let broadcasts = app.scope(async || laravel::broadcast::fake()).await;

    app.get("/")
        .await
        .assert_see("/build/app.js")
        .assert_see("/build/app.css");
    app.get("/")
        .header("X-Inertia", "true")
        .await
        .assert_ok()
        .assert_json_path("props.inertiauiInbox", Value::Null);
    app.get("/_inertia-notifications")
        .header("Accept", "application/json")
        .await
        .assert_status(401);

    let credentials = json!({"email":"reader@example.test", "password":"demo-password"});
    app.post("/register")
        .json(&credentials)
        .await
        .assert_status(201);
    let login = app.post("/login").json(&credentials).await;
    login.assert_no_content();
    for (channel, status) in [("private-user.1", 200), ("private-user.2", 403)] {
        app.post("/broadcasting/auth")
            .with_cookies_from(&login)
            .json(json!({"socket_id":"12.34","channel_name":channel}))
            .await
            .assert_status(status);
    }

    app.post("/notify")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/notifications");
    // Read the first toast, then create a second page worth of records.
    app.get("/notifications")
        .with_cookies_from(&login)
        .header("X-Inertia", "true")
        .await
        .assert_ok();
    let redirect = app.post("/notify").with_cookies_from(&login).await;
    redirect.assert_redirect_to("/notifications");
    let page = app
        .get("/notifications")
        .with_cookies_from(&login)
        .with_cookies_from(&redirect)
        .header("X-Inertia", "true")
        .await;
    page.assert_ok()
        .assert_json_path(
            "flash.inertiaui.toasts.0.title",
            "Your Laravel notification arrived",
        )
        .assert_json_path("props.inertiauiInbox.unread", 2)
        .assert_json_path("props.inertiauiInbox.channel", "user.1")
        .assert_json_path("scrollProps.notifications.pageName", "cursor");
    let data = page.json();
    let item = data["props"]["notifications"]["data"][0]["id"]
        .as_str()
        .unwrap();
    let cursor = data["scrollProps"]["notifications"]["nextPage"]
        .as_str()
        .unwrap();
    let next = app
        .get(format!("/notifications?cursor={cursor}"))
        .with_cookies_from(&login)
        .header("X-Inertia", "true")
        .header("X-Inertia-Partial-Component", "Notifications")
        .header("X-Inertia-Partial-Data", "notifications")
        .await;
    next.assert_ok()
        .assert_json_path("props.inertiauiInbox.unread", 2)
        .assert_json_path("scrollProps.notifications.currentPage", cursor)
        .assert_json_path("scrollProps.notifications.nextPage", Value::Null);
    assert!(next.json()["flash"]["inertiaui"]["toasts"].is_null());
    assert!(next.json()["scrollProps"]["notifications"]["previousPage"].is_string());
    assert_ne!(next.json()["props"]["notifications"]["data"][0]["id"], item);

    let path = format!("/_inertia-notifications/{item}");
    app.get(&path)
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_json_path("item.id", item);
    app.post(format!("{path}/read"))
        .with_cookies_from(&login)
        .header("sec-fetch-site", "cross-site")
        .json(json!({}))
        .await
        .assert_status(419);
    app.post(format!("{path}/read"))
        .with_cookies_from(&login)
        .header("X-Socket-ID", "12.34")
        .json(json!({}))
        .await
        .assert_ok();
    app.get("/_inertia-notifications/counts")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_json_path("counts.unread", 1);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let events = broadcasts.broadcast_named("inertiaui.inbox.changed");
            if let Some(event) = events.first() {
                assert_eq!(event.channels, ["private-user.1"]);
                assert_eq!(event.socket.as_deref(), Some("12.34"));
                assert_eq!(event.payload["change"]["id"], item);
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("Laravel received the committed inbox change");

    app.post("/_inertia-notifications/preferences")
        .with_cookies_from(&login)
        .json(json!({"preferences":{"updates":{"inbox":false}}}))
        .await
        .assert_ok();
    let suppressed = app.post("/notify").with_cookies_from(&login).await;
    suppressed.assert_redirect_to("/notifications");
    let after = app
        .get("/notifications")
        .with_cookies_from(&suppressed)
        .header("X-Inertia", "true")
        .await;
    after
        .assert_ok()
        .assert_json_path("props.inertiauiInbox.unread", 1);
    assert!(after.json()["flash"]["inertiaui"]["toasts"].is_null());

    let credentials = json!({"email":"someone-else@example.test","password":"other-password"});
    app.post("/register")
        .json(&credentials)
        .await
        .assert_status(201);
    let other = app.post("/login").json(&credentials).await;
    other.assert_no_content();
    app.get(&path)
        .with_cookies_from(&other)
        .await
        .assert_status(404);
    let logout = app.post("/logout").with_cookies_from(&login).await;
    logout.assert_no_content();
    app.get("/_inertia-notifications/counts")
        .with_cookies_from(&logout)
        .await
        .assert_status(401);
}

#[tokio::test]
#[ignore = "requires the local frontend build"]
async fn laravel_serves_the_frontend_build() -> laravel::Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = configure(Notifications::sqlite())
        .for_testing(root)
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .create();
    for asset in ["app.js", "app.css"] {
        let built = std::fs::read(root.join("public/build").join(asset))?;
        assert!(!built.is_empty());
        let response = app.get(format!("/build/{asset}")).await;
        response.assert_ok();
        assert!(
            response.text().as_bytes() == built,
            "Laravel returned different content for {asset}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn configured_center_serves_public_worker_at_its_own_prefix() -> laravel::Result<()> {
    let (public, private) = Vapid::generate_keys()?;
    let push = PushConfig::new(&public, &private, "mailto:demo@example.test")?;
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;
    let mut center = NotificationCenter::new(pool).with_push(push, &[19; 32])?;
    center.config.prefix = "/alerts".to_string();
    let app = configure(Notifications::new(center))
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .create();
    app.command("migrate").await.assert_successful();
    app.get("/alerts/push/worker.js")
        .await
        .assert_ok()
        .assert_see("push");
    app.get("/alerts/counts").await.assert_status(401);
    app.get("/_inertia-notifications/counts")
        .await
        .assert_status(404);
    let credentials = json!({"email":"device@example.test","password":"demo-password"});
    app.post("/register")
        .json(&credentials)
        .await
        .assert_status(201);
    let login = app
        .post("/login")
        .cookie(DEVICE_COOKIE, "invalid")
        .json(&credentials)
        .await;
    login.assert_no_content();
    assert!(
        login
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .any(|cookie| {
                cookie
                    .to_str()
                    .is_ok_and(|s| s.starts_with(DEVICE_COOKIE) && s.contains("Max-Age=0"))
            })
    );
    app.get("/")
        .with_cookies_from(&login)
        .header("X-Inertia", "true")
        .await
        .assert_ok()
        .assert_json_path("props.inertiauiInbox.url", "/alerts");
    Ok(())
}

#[tokio::test]
async fn synchronous_toast_only_flashes_a_new_delivery_to_the_current_user() -> laravel::Result<()>
{
    const OWN: &str = "d5960198-725d-44d8-88fe-df600ffc7963";
    const OTHER: &str = "0e8537f9-dd49-4ec6-80ff-73760eab12a4";
    const QUEUED: &str = "47a05f56-93dc-420c-8462-b96dc5f2d472";
    struct Delivery(&'static str);

    #[laravel::notification]
    impl Delivery {
        #[via(Inbox)]
        fn inbox(&self, _: &User) -> InboxDelivery {
            InboxDelivery::with_id(self.0, "test", InboxMessage::new("Test").toast("success"))
        }
    }

    async fn dispatch(user: Authenticated<User>) -> laravel::Result<Redirect> {
        let other = User::find_or_fail(2).await?;
        for (recipient, id) in [(&user.0, OWN), (&user.0, OWN), (&other, OTHER)] {
            notification::to(recipient).send(Delivery(id)).await?;
        }
        // Laravel runs the sync queue before this handler returns, in a job context.
        notification::to(&user.0).queue(Delivery(QUEUED)).await?;
        Ok(Redirect::to("/"))
    }
    let database = tempfile::tempdir()?;
    let app = configure(Notifications::sqlite())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env(
            "DATABASE_URL",
            format!("sqlite://{}/app.sqlite?mode=rwc", database.path().display()),
        )
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes.post("/test-dispatch", dispatch);
            });
        })
        .create();
    app.command("migrate").await.assert_successful();
    let account = |email| json!({"email":email,"password":"demo-password"});
    let first = account("first@example.test");
    let second = account("second@example.test");
    app.post("/register").json(&first).await.assert_status(201);
    app.post("/register").json(&second).await.assert_status(201);
    let login = app.post("/login").json(&first).await;
    login.assert_no_content();
    let redirect = app.post("/test-dispatch").with_cookies_from(&login).await;
    redirect.assert_redirect_to("/");
    let page = app
        .get("/")
        .with_cookies_from(&redirect)
        .header("X-Inertia", "true")
        .await;
    page.assert_ok()
        .assert_json_path("props.inertiauiInbox.unread", 2);
    let flash = page.json();
    let toasts = flash["flash"]["inertiaui"]["toasts"].as_array().unwrap();
    assert_eq!(toasts.len(), 1);
    assert_eq!(toasts[0]["id"], format!("inertiaui-inbox-{OWN}"));
    app.get(format!("/_inertia-notifications/{QUEUED}"))
        .with_cookies_from(&login)
        .await
        .assert_ok();
    let other_login = app.post("/login").json(&second).await;
    other_login.assert_no_content();
    app.get(format!("/_inertia-notifications/{OTHER}"))
        .with_cookies_from(&other_login)
        .await
        .assert_ok();
    let other_page = app
        .get("/")
        .with_cookies_from(&other_login)
        .header("X-Inertia", "true")
        .await;
    assert!(other_page.json()["flash"]["inertiaui"]["toasts"].is_null());
    Ok(())
}

#[tokio::test]
async fn controller_toasts_stay_in_their_sessions_across_overlapping_requests()
-> laravel::Result<()> {
    use inertiaui_notifications::Toast;
    use inertiaui_notifications_core::toast::ToastConfig;
    use laravel::routing::Params;
    use std::sync::Arc;
    use tokio::sync::Barrier;

    let both_in_handler = Arc::new(Barrier::new(2));
    let config = ToastConfig::default()
        .configure_using(|toast| toast.duration(7_500))
        .translator(|key, _| format!("Saved {key}"));
    let app = configure(Notifications::sqlite())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_config(|config, _| {
            config.set(ToastConfig::default().configure_using(|toast| toast.duration(2_000)));
        })
        .with_middleware(move |middleware, _| {
            middleware.prepend(laravel::http::layer(axum::Extension(config)));
        })
        .with_routing(move |routing, _| {
            routing.web(|routes| {
                routes.post("/flash/{name}", move |Params(name): Params<String>| {
                    let barrier = both_in_handler.clone();
                    async move {
                        barrier.wait().await;
                        Toast::success(name).flash()?;
                        // Both flashes happen while both request scopes are active.
                        barrier.wait().await;
                        Ok::<_, laravel::Error>(Redirect::to("/"))
                    }
                });
            });
        })
        .create();
    let alice = app.get("/").await;
    let bob = app.get("/").await;
    let (alice_redirect, bob_redirect) =
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(
                async { app.post("/flash/Alice").with_cookies_from(&alice).await },
                async { app.post("/flash/Bob").with_cookies_from(&bob).await },
            )
        })
        .await
        .expect("both session-backed handlers should overlap");
    for (redirect, title) in [(alice_redirect, "Saved Alice"), (bob_redirect, "Saved Bob")] {
        redirect.assert_redirect_to("/");
        let page = app
            .get("/")
            .with_cookies_from(&redirect)
            .header("X-Inertia", "true")
            .await;
        page.assert_ok()
            .assert_json_path("flash.inertiaui.toasts.0.title", title)
            .assert_json_path("flash.inertiaui.toasts.0.type", "success")
            .assert_json_path("flash.inertiaui.toasts.0.duration", 7_500);
        assert_eq!(
            page.json()["flash"]["inertiaui"]["toasts"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let next = app
            .get("/")
            .with_cookies_from(&page)
            .header("X-Inertia", "true")
            .await;
        next.assert_ok();
        assert!(next.json()["flash"]["inertiaui"]["toasts"].is_null());
    }
    Ok(())
}

#[derive(laravel::queue::Queueable)]
struct FlashFromJob;

#[laravel::queue::job]
impl FlashFromJob {
    async fn handle(self) -> laravel::Result<()> {
        inertiaui_notifications::Toast::success("Job toast").flash()?;
        Ok(())
    }
}

#[tokio::test]
async fn controller_toasts_reach_json_headers_with_the_configured_defaults_and_ignore_the_sync_job()
-> laravel::Result<()> {
    use inertiaui_notifications::Toast;
    use inertiaui_notifications_core::toast::{ToastConfig, ToastHeader};

    async fn save() -> laravel::Result<axum::Json<Value>> {
        laravel::queue::dispatch_sync(FlashFromJob).await?;
        Toast::success("Saved").flash()?;
        Ok(axum::Json(json!({"saved": true})))
    }
    let app = configure(Notifications::sqlite())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_config(|config, _| {
            config.set(ToastConfig::default().configure_using(|toast| toast.duration(2_000)));
        })
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes.post("/save", save);
            });
        })
        .create();
    let response = app.post("/save").header(ToastHeader::NAME, "true").await;
    response
        .assert_ok()
        .assert_exact_json(json!({"saved": true}));
    let toasts = ToastHeader::get(response.headers());
    assert_eq!(toasts.len(), 1);
    assert_eq!(toasts[0]["title"], "Saved");
    assert_eq!(toasts[0]["duration"], 2_000);
    let page = app
        .get("/")
        .with_cookies_from(&response)
        .header("X-Inertia", "true")
        .await;
    page.assert_ok();
    assert!(page.json()["flash"]["inertiaui"]["toasts"].is_null());
    Ok(())
}

#[tokio::test]
async fn flashing_an_invalid_toast_returns_an_error() {
    use inertiaui_notifications::{Toast, ToastAction};

    async fn open() -> axum::Json<Value> {
        let flashed = Toast::success("Export ready")
            .action(ToastAction::new("Open").post("/exports/7").external())
            .flash();
        axum::Json(json!({"invalid": flashed.is_err()}))
    }
    let app = configure(Notifications::sqlite())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes.post("/open", open);
            });
        })
        .create();
    app.post("/open")
        .await
        .assert_ok()
        .assert_exact_json(json!({"invalid": true}));
}

mod inbox_page;
mod setup_dx;
