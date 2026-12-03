use super::*;
use inertiaui_notifications::SHARED_PROP;
use inertiaui_notifications::inbox::InboxScope;
use inertiaui_notifications::store::InboxStore;
use inertiaui_notifications::{Announcement, ToastAction};
use laravel::http::Request;
use laravel::inertia::Props;
use laravel::notification::Channel;

struct Viewer(Option<InboxRoute>);

impl Receives<Inbox> for Viewer {
    fn route(&self) -> Option<InboxRoute> {
        self.0.clone()
    }
}

#[tokio::test]
async fn publish_and_count_announcements_in_the_current_app() -> laravel::Result<()> {
    assert!(
        Announcement::new("Invalid")
            .try_action(ToastAction::new("Missing URL"))
            .is_err()
    );
    let announcement = Announcement::new("Maintenance")
        .body("On Sunday")
        .try_action(ToastAction::new("Status").url("/status"))?
        .audience("staff")
        .context("team:1");
    let invalid = Announcement::new("Invalid").try_action(
        ToastAction::new("Approve")
            .post("/approve")
            .result("Approved"),
    )?;
    let route = InboxRoute(Recipient::new("user", 3)).context("team:1");
    let staff = Viewer(Some(route.clone().audience("staff")));
    let app = configure(Notifications::sqlite())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_config(|config, _| {
            config.section_mut::<CenterConfig>().broadcast_announcements = true;
        })
        .create();

    app.scope(async || -> laravel::Result<()> {
        let broadcasts = laravel::broadcast::fake();
        assert!(invalid.publish().await.is_err());
        assert_eq!(Inbox::counts(&staff).await?.unread, 0);
        assert!(
            broadcasts
                .broadcast_named("inertiaui.announcement.published")
                .is_empty()
        );

        let id = announcement.publish().await?;
        let counts = Inbox::counts(&staff).await?;
        assert_eq!((counts.unread, counts.unseen), (1, 1));
        assert_eq!(counts.latest_ids, [id.as_str()]);
        assert_eq!(Inbox::counts(&Viewer(Some(route.clone()))).await?.unread, 0);
        let other_team = Viewer(Some(route.clone().audience("staff").context("team:2")));
        assert_eq!(Inbox::counts(&other_team).await?.unread, 0);
        assert_eq!(
            Inbox::counts(&Viewer(None)).await.unwrap_err().status(),
            StatusCode::FORBIDDEN
        );

        let events = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let events = broadcasts.broadcast_named("inertiaui.announcement.published");
                if !events.is_empty() {
                    break events;
                }
                tokio::task::yield_now().await;
            }
        })
        .await?;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].channels, ["private-inertiaui.announcements"]);
        assert_eq!(events[0].payload, json!({"id": id, "context": "team:1"}));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn update_and_retract_keyed_notifications_of_every_user_or_one() -> laravel::Result<()> {
    async fn title(center: &NotificationCenter, user: u32, id: &str) -> laravel::Result<Value> {
        let owner = Recipient::new("user", user).owner();
        let item = center.inbox.find_notification(&owner, id).await?;
        Ok(item.map_or(Value::Null, |item| item["title"].clone()))
    }

    let first = Viewer(Some(InboxRoute(Recipient::new("user", 1))));
    let mut team = Recipient::new("user", 2);
    team.broadcast_channel = Some("teams.2".into());
    let second = Viewer(Some(InboxRoute(team)));
    let app = configure(Notifications::sqlite())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_config(|config, _| {
            config.section_mut::<CenterConfig>().broadcast_changes = true;
        })
        .create();

    app.scope(async || -> laravel::Result<()> {
        let broadcasts = laravel::broadcast::fake();
        let center = laravel::resolve::<NotificationCenter>().await?;
        let (mut exports, mut others) = (Vec::new(), Vec::new());
        for viewer in [&first, &second] {
            let route = viewer.route().unwrap().0;
            for (key, ids) in [("export-1", &mut exports), ("export-2", &mut others)] {
                let message = InboxMessage::new("Exporting").key(key);
                let item = center.notify(&route, "Export", &message).await?.unwrap();
                ids.push(item["id"].as_str().unwrap().to_owned());
            }
        }

        let ready = InboxMessage::new("Ready for you");
        assert_eq!(Inbox::update_for(&second, "export-1", ready).await?, 1);
        assert_eq!(title(&center, 1, &exports[0]).await?, "Exporting");
        assert_eq!(title(&center, 2, &exports[1]).await?, "Ready for you");
        let events = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let events = broadcasts.broadcast_named("inertiaui.inbox.changed");
                if !events.is_empty() {
                    break events;
                }
                tokio::task::yield_now().await;
            }
        })
        .await?;
        assert_eq!(events[0].channels, ["private-teams.2"]);

        assert_eq!(
            Inbox::update("export-1", InboxMessage::new("Ready")).await?,
            2
        );
        assert_eq!(title(&center, 1, &exports[0]).await?, "Ready");
        assert_eq!(title(&center, 2, &exports[1]).await?, "Ready");
        assert_eq!(title(&center, 1, &others[0]).await?, "Exporting");

        assert_eq!(Inbox::retract_for(&first, "export-1").await?, 1);
        assert_eq!(title(&center, 1, &exports[0]).await?, Value::Null);
        assert_eq!(title(&center, 2, &exports[1]).await?, "Ready");
        assert_eq!(Inbox::retract(format!("export-{}", 1)).await?, 1);
        assert_eq!(title(&center, 2, &exports[1]).await?, Value::Null);
        assert_eq!(title(&center, 2, &others[1]).await?, "Exporting");

        let nobody = Viewer(None);
        assert_eq!(
            Inbox::update_for(&nobody, "export-2", InboxMessage::new("No")).await?,
            0
        );
        assert_eq!(Inbox::retract_for(&nobody, "export-2").await?, 0);
        assert_eq!(title(&center, 1, &others[0]).await?, "Exporting");
        Ok(())
    })
    .await
}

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
    assert_eq!(center.counts_for(&route.0).await?.unread, 2);
    Ok(())
}
