use super::*;
use inertiaui_notifications::InboxTab;

#[derive(Clone, Authenticatable)]
struct WithoutInbox {
    id: u64,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

impl Receives<Inbox> for WithoutInbox {
    fn route(&self) -> Option<InboxRoute> {
        None
    }
}

#[tokio::test]
async fn page_scopes_filters_and_paginates_the_authenticated_inbox() -> laravel::Result<()> {
    let app = configure(Notifications::default())
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("DB_MAX_CONNECTIONS", "1")
        .with_config(|config, _| {
            let center = config.section_mut::<CenterConfig>();
            center.actions.clear();
            center.tabs.insert(
                "production".into(),
                InboxTab {
                    label: "Production".into(),
                    category: Some("billing".into()),
                    data: [("environment".into(), "prod".into())]
                        .into_iter()
                        .collect(),
                },
            );
        })
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes.get(
                    "/team-inbox",
                    |inbox: InboxPage<User>, request: laravel::http::Request| async move {
                        inertia::render(
                            "Notifications",
                            inbox
                                .per_page(1)
                                .props()
                                .with("team", "East")
                                .with("path", request.path()),
                        )
                    },
                );
                routes.get(
                    "/inbox-access",
                    |page: InboxPage<WithoutInbox>| async move {
                        inertia::render("Notifications", page)
                    },
                );
            });
        })
        .create();
    app.command("migrate").await.assert_successful();
    app.get("/notifications")
        .header("Accept", "application/json")
        .await
        .assert_status(401);
    app.get("/inbox-access")
        .acting_as(&WithoutInbox {
            id: 8,
            password: None,
            remember_token: None,
        })
        .await
        .assert_status(403);

    let credentials = json!({"email":"inbox@example.test", "password":"demo-password"});
    app.post("/register")
        .json(&credentials)
        .await
        .assert_status(201);
    let login = app.post("/login").json(&credentials).await;
    login.assert_no_content();
    let center = app.resolve::<NotificationCenter>().await;
    app.scope(async || -> laravel::Result<()> {
        for (owner, category, environment) in [
            (1, "billing", "prod"),
            (1, "billing", "prod"),
            (1, "billing", "staging"),
            (1, "alerts", "prod"),
            (2, "billing", "prod"),
        ] {
            let message = InboxMessage::new("Update").category(category).with(
                [("environment".into(), environment.into())]
                    .into_iter()
                    .collect(),
            );
            center
                .inbox
                .record(
                    &Recipient::new(User::META.morph, owner).owner(),
                    &laravel::str::uuid().to_string(),
                    "update",
                    &message,
                )
                .await?;
        }
        Ok(())
    })
    .await?;
    let get_page = |path| {
        app.get(path)
            .with_cookies_from(&login)
            .header("X-Inertia", "true")
    };
    let path = "/team-inbox?filter=production&category=billing";
    let response = get_page(path.to_owned()).await;
    response
        .assert_ok()
        .assert_json_path("props.team", "East")
        .assert_json_path("props.filter", "production")
        .assert_json_path("props.category", "billing")
        .assert_json_path("props.notifications.data.0.data.environment", "prod")
        .assert_json_path("scrollProps.notifications.pageName", "cursor");
    let page = response.json();
    let first = &page["props"]["notifications"]["data"];
    assert_eq!(first.as_array().unwrap().len(), 1);
    assert_eq!(page["props"]["path"], "/team-inbox");
    let cursor = page["scrollProps"]["notifications"]["nextPage"]
        .as_str()
        .unwrap();
    let next = get_page(format!("{path}&cursor={cursor}")).await;
    next.assert_ok()
        .assert_json_path("scrollProps.notifications.currentPage", cursor)
        .assert_json_path("scrollProps.notifications.nextPage", Value::Null);
    let second_page = next.json();
    assert_ne!(
        first[0]["id"],
        second_page["props"]["notifications"]["data"][0]["id"]
    );
    let previous = second_page["scrollProps"]["notifications"]["previousPage"]
        .as_str()
        .unwrap();
    let back = get_page(format!("{path}&cursor={previous}")).await;
    assert_eq!(
        back.json()["props"]["notifications"]["data"][0]["id"],
        first[0]["id"]
    );
    for unavailable in ["no-such-tab", "snoozed", "archived"] {
        let response = get_page(format!("/notifications?filter={unavailable}")).await;
        response.assert_ok().assert_json_path("props.filter", "all");
        assert_eq!(
            response.json()["props"]["notifications"]["data"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        app.get(format!("/_inertia-notifications?filter={unavailable}"))
            .with_cookies_from(&login)
            .await
            .assert_status(422);
    }
    let empty = get_page("/team-inbox?filter=production&category=alerts".into()).await;
    empty
        .assert_ok()
        .assert_json_path("props.notifications.data", json!([]));
    let partial = get_page(path.to_owned())
        .header("X-Inertia-Partial-Component", "Notifications")
        .header("X-Inertia-Partial-Data", "team")
        .await;
    partial.assert_ok().assert_json_path("props.team", "East");
    assert!(partial.json()["props"].get("notifications").is_none());
    Ok(())
}
