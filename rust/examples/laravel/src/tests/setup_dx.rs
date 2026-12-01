use super::*;
use inertia_notifications::SHARED_PROP;
use inertia_notifications::inbox::InboxScope;
use inertia_notifications::store::InboxStore;
use laravel::http::Request;
use laravel::inertia::Props;
use laravel::notification::Channel;

#[tokio::test]
async fn default_provider_writes_to_the_registered_notification_pool() -> laravel::Result<()> {
    let dedicated = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;
    let store = InboxStore::new(dedicated.clone());
    let app = configure(Notifications::default())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_services(move |services| {
            services.instance(dedicated);
        })
        .create();

    let user = Recipient::new("User", 17);
    app.scope(async || -> laravel::Result<()> {
        let center = laravel::resolve::<NotificationCenter>().await?;
        center
            .notify(
                &user,
                "Update",
                &InboxMessage::new("From the registered pool"),
            )
            .await?;
        Ok(())
    })
    .await?;
    let summary = store.summary(&InboxScope::new(user.owner())).await?;
    assert_eq!(summary["unread"], 1);
    Ok(())
}

struct AppSharedProps;

impl inertia::Middleware for AppSharedProps {
    fn version(&self) -> Option<String> {
        Some("application-assets".into())
    }

    async fn share(&self, _: &Request) -> laravel::Result<Props> {
        Ok(Props::new()
            .with(
                SHARED_PROP,
                inertia::always(json!({"managedBy":"application"})),
            )
            .with("appName", "Notifications demo"))
    }
}

#[tokio::test]
async fn middleware_keeps_the_applications_shared_inbox_and_asset_version() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes.inertia("/", "Home");
            });
        })
        .with_middleware(|stack, _| {
            stack.web(|web| {
                web.append(middleware::<User>(AppSharedProps));
            });
        })
        .create();

    app.get("/")
        .header("X-Inertia", "true")
        .header("X-Inertia-Version", "application-assets")
        .await
        .assert_ok()
        .assert_json_path("version", "application-assets")
        .assert_json_path("props.appName", "Notifications demo")
        .assert_json_path("props.inertiauiInbox", json!({"managedBy":"application"}));
}

#[tokio::test]
async fn serialized_inbox_delivery_retries_reuse_the_prepared_id() -> laravel::Result<()> {
    let app = configure(Notifications::sqlite())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .create();
    let route = InboxRoute(Recipient::new("User", 32));
    let message = InboxMessage::new("Deployment finished");
    let prepared = InboxDelivery::new("Deployment", message.clone());
    let another = InboxDelivery::new("Deployment", message.clone());
    assert!(laravel::str::Uuid::try_parse(&prepared.id).is_ok());
    assert_ne!(another.id, prepared.id);

    let queued = serde_json::to_vec(&prepared)?;
    app.scope(async || -> laravel::Result<()> {
        for _ in 0..2 {
            let retry: InboxDelivery = serde_json::from_slice(&queued)?;
            assert_eq!(retry.id, prepared.id);
            <Inbox as Channel>::send(route.clone(), retry).await?;
        }
        let explicit = InboxDelivery::with_id(&prepared.id, "Deployment", message);
        <Inbox as Channel>::send(route.clone(), explicit).await?;
        <Inbox as Channel>::send(route.clone(), another).await?;
        Ok(())
    })
    .await?;

    let center = app.resolve::<NotificationCenter>().await;
    let summary = center
        .inbox
        .summary(&InboxScope::new(route.0.owner()))
        .await?;
    assert_eq!(summary["unread"], 2);
    Ok(())
}
