use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::Response,
};
use inertiaui_notifications::{
    Broadcast, DEFAULT_PREFIX, InboxMessage, NotificationCenter, Recipient, router,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;
use uuid::Uuid;

mod common;
use common::application;

async fn request(
    app: &Router,
    method: &str,
    user: Option<&Recipient>,
    path: &str,
    body: Option<Value>,
    headers: &[(&str, &str)],
) -> Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(format!("{DEFAULT_PREFIX}{path}"));
    if let Some(user) = user {
        builder = builder.extension(user.clone());
    }
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    if method == "POST" {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |value| Body::from(value.to_string()));
    app.clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap()
}

async fn data(response: Response, status: StatusCode) -> Value {
    assert_eq!(response.status(), status);
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[laravel::test(app = application)]
async fn marking_a_personal_notification_as_read_broadcasts_once_across_retries() {
    let events = Arc::new(Mutex::new(Vec::<Broadcast>::new()));
    let mut center = NotificationCenter::new().with_broadcaster({
        let events = events.clone();
        move |event| events.lock().unwrap().push(event)
    });
    center.config.broadcast_changes = true;
    let user = Recipient::new("user", 5);
    let id = Uuid::new_v4().to_string();
    center
        .deliver(
            &user,
            &id,
            "invoice",
            &InboxMessage::new("Paid").url("/invoice"),
        )
        .await
        .unwrap();
    assert!(
        !center
            .mark_as_read(&Recipient::new("user", 7), &id)
            .await
            .unwrap()
    );
    let app = router(center.clone());
    let path = format!("/{id}/open");
    let (a, b) = tokio::join!(
        center.mark_as_read(&user, &id),
        center.mark_as_read(&user, &id)
    );
    assert_ne!(a.unwrap(), b.unwrap());
    let opened = request(&app, "GET", Some(&user), &path, None, &[]).await;
    assert_eq!(opened.status(), StatusCode::FOUND);
    assert_eq!(
        opened.headers()[header::LOCATION],
        "http://localhost/invoice"
    );
    let events = events.lock().unwrap();
    let changes: Vec<_> = events
        .iter()
        .filter(|e| e.event == "inertiaui.inbox.changed")
        .collect();
    assert_eq!(changes.len(), 1);
    let event = changes[0];
    assert_eq!(event.channel, user.channel());
    assert_eq!(event.except_socket, None);
    assert_eq!(event.payload["counts"]["unread"], 0);
    assert!(event.payload["change"]["readAt"].is_string());
    assert!(event.payload["change"]["seenAt"].is_string());
}

#[laravel::test(app = application)]
async fn php_inbox_fixture_round_trips_through_the_rust_router() {
    let mut center = NotificationCenter::new();
    let events = Arc::new(Mutex::new(Vec::<Broadcast>::new()));
    let received = events.clone();
    center = center.with_broadcaster(move |event| received.lock().unwrap().push(event));
    center.config.broadcast_changes = true;
    let user = Recipient::new("User", 1);
    let other = Recipient::new("User", 2);
    let fixture: Value =
        serde_json::from_str(include_str!("../../tests/Fixtures/inbox.json")).unwrap();
    let expected = &fixture["index"]["items"][0];
    let id = expected["id"].as_str().unwrap();
    let message = InboxMessage::new("Invoice INV-7 paid")
        .body("Sophie paid $120.00.")
        .group("invoice:7")
        .category("billing")
        .url("/invoices/7")
        .action(expected["actions"][0].clone())
        .toast("info")
        .with(expected["data"].as_object().unwrap().clone());
    center
        .deliver(&user, id, expected["type"].as_str().unwrap(), &message)
        .await
        .unwrap();
    let app = router(center.clone());
    for path in ["", "/", "?cursor=malformed"] {
        let page = data(
            request(&app, "GET", Some(&user), path, None, &[]).await,
            StatusCode::OK,
        )
        .await;
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        for (key, value) in expected.as_object().unwrap() {
            if key == "revision" {
                assert!(page["items"][0][key].is_number());
            } else if key == "createdAt" {
                assert!(
                    page["items"][0][key]
                        .as_str()
                        .unwrap()
                        .parse::<jiff::Timestamp>()
                        .is_ok()
                );
            } else {
                assert_eq!(&page["items"][0][key], value, "{key}");
            }
        }
        assert_eq!(page["counts"]["categories"], json!({"billing":1}));
        assert_eq!(page["counts"]["latestIds"], json!([id]));
        assert!(page["counts"].get("context").is_none());
    }
    let path = format!("/{id}/read");
    let r = request(&app, "POST", Some(&other), &path, None, &[]).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    let read = data(
        request(
            &app,
            "POST",
            Some(&user),
            &path,
            None,
            &[("x-socket-id", "10.55")],
        )
        .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(read["counts"]["unread"], 0);
    assert_eq!(read["change"]["kind"], "item");
    assert_eq!(read["change"]["id"], id);
    let received = events.lock().unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].channel, "User.1");
    assert_eq!(received[0].except_socket.as_deref(), Some("10.55"));
    assert_eq!(received[0].payload, read);
}

#[laravel::test(app = application)]
async fn validates_authentication_actions_queries_and_preference_bodies() {
    let center = NotificationCenter::new();
    let user = Recipient::new("User", 42);
    let share = center.shared_prop(&user, None).await.unwrap();
    assert_eq!(share["url"], DEFAULT_PREFIX);
    assert_eq!(share["pause"], Value::Null);
    assert_eq!(
        share["allowedActions"],
        json!(["snooze", "archive", "mute"])
    );
    let app = router(center);
    for path in ["", "/counts", "/preferences", "/push/devices"] {
        assert_eq!(
            request(&app, "GET", None, path, None, &[]).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let id = Uuid::new_v4().to_string();
    for (path, body) in [
        (format!("/{id}/delete"), None),
        ("/batch".into(), Some(json!({"action":"delete"}))),
        ("/pause".into(), None),
        ("/push/subscribe".into(), None),
    ] {
        assert_eq!(
            request(&app, "POST", Some(&user), &path, body, &[])
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
    }
    for path in ["?per_page=101", "?filter=unsupported"] {
        assert_eq!(
            request(&app, "GET", Some(&user), path, None, &[])
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    for (path, body) in [
        ("/preferences", json!({"timezone":"UTC"})),
        ("/seen/items", json!({"ids":["someone-else"]})),
        (
            "/batch",
            json!({"action":"snooze","ids":[id],"until":"1970-01-01T00:00:00Z"}),
        ),
    ] {
        assert_eq!(
            request(&app, "POST", Some(&user), path, Some(body), &[])
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let r = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("{DEFAULT_PREFIX}/read"))
                .extension(user)
                .header(header::CONTENT_TYPE, "text/plain")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[laravel::test(app = application)]
async fn preference_routes_filter_categories_and_preserve_hidden_settings() {
    use inertiaui_notifications::InboxRoute;
    use inertiaui_notifications::preferences::{Category, Group};

    let mut center = NotificationCenter::new();
    center
        .config
        .preferences
        .groups
        .insert("finance".into(), Group::default());
    center
        .config
        .preferences
        .categories
        .insert("comments".into(), Category::default());
    center.config.preferences.categories.insert(
        "billing".into(),
        Category {
            digest: true,
            group: Some("finance".into()),
            ..Default::default()
        },
    );
    let app = router(center);
    let user = Recipient::new("User", 42);
    let initial = data(
        request(
            &app,
            "POST",
            Some(&user),
            "/preferences",
            Some(json!({
                "preferences":{"billing":{"mail":false}},
                "frequencies":{"billing":"daily"}
            })),
            &[],
        )
        .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(initial["categories"].as_array().unwrap().len(), 2);

    let scoped = InboxRoute(user.clone())
        .preference_categories(["comments"])
        .0;
    let visible = data(
        request(&app, "GET", Some(&scoped), "/preferences", None, &[]).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(visible["categories"], json!([initial["categories"][0]]));
    assert_eq!(visible["groups"], json!([]));
    let changed = data(
        request(
            &app,
            "POST",
            Some(&scoped),
            "/preferences",
            Some(json!({
                "preferences":{"billing":{"mail":true},"comments":{"inbox":false}},
                "frequencies":{"billing":"weekly"},
                "channels":{"mail":false}
            })),
            &[],
        )
        .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(changed["categories"][0]["channels"]["inbox"], false);
    assert_eq!(changed["categories"].as_array().unwrap().len(), 1);
    assert_eq!(changed["channels"][1]["enabled"], false);

    let hidden = InboxRoute(user.clone())
        .preference_categories(Vec::<String>::new())
        .0;
    let changed = data(
        request(
            &app,
            "POST",
            Some(&hidden),
            "/preferences",
            Some(json!({
                "preferences":{"billing":{"mail":true},"comments":{"inbox":true}},
                "frequencies":{"billing":"instant"},
                "channels":{"mail":true}
            })),
            &[],
        )
        .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(changed["categories"], json!([]));
    assert_eq!(changed["groups"], json!([]));
    assert_eq!(changed["channels"][1]["enabled"], true);
    let ignored = data(
        request(
            &app,
            "POST",
            Some(&hidden),
            "/preferences",
            Some(json!({
                "preferences":{"billing":{"mail":true}},"frequencies":{"billing":"weekly"}
            })),
            &[],
        )
        .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(ignored, changed);

    let revealed = data(
        request(&app, "GET", Some(&user), "/preferences", None, &[]).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(revealed["categories"][0]["channels"]["inbox"], false);
    assert_eq!(revealed["categories"][1], initial["categories"][1]);
    assert_eq!(revealed["groups"], initial["groups"]);
    let other = InboxRoute(Recipient::new("User", 43))
        .preference_categories(["billing"])
        .0;
    let untouched = data(
        request(&app, "GET", Some(&other), "/preferences", None, &[]).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(untouched["categories"][0]["key"], "billing");
    assert_eq!(untouched["categories"][0]["channels"]["mail"], true);
    assert_eq!(untouched["categories"][0]["frequency"], "instant");
    for body in [
        json!({"preferences":{"billing":{"mail":"yes"}}}),
        json!({"frequencies":{"billing":"never"}}),
    ] {
        assert_eq!(
            request(&app, "POST", Some(&hidden), "/preferences", Some(body), &[])
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}

#[laravel::test(app = application)]
async fn opening_push_marks_only_the_recipient_row_and_handles_inertia_locations() {
    let center = NotificationCenter::new();
    let sender = Recipient::new("User", 1);
    let mut reader = sender.clone();
    reader.context = Some("team-B".into());
    let app = router(center.clone());
    for (target, status, header, location) in [
        (
            "/billing",
            StatusCode::FOUND,
            "location",
            "http://localhost/billing",
        ),
        (
            "https://example.test/a",
            StatusCode::CONFLICT,
            "x-inertia-location",
            "https://example.test/a",
        ),
        ("javascript:alert(1)", StatusCode::FOUND, "location", "/"),
    ] {
        let id = Uuid::new_v4().to_string();
        let msg = InboxMessage::new("Invoice").context("team-A").url(target);
        center.deliver(&sender, &id, "Invoice", &msg).await.unwrap();
        let path = format!("/{id}/open");
        let denied = request(
            &app,
            "GET",
            Some(&Recipient::new("Team", 1)),
            &path,
            None,
            &[],
        )
        .await;
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
        let response = request(
            &app,
            "GET",
            Some(&reader),
            &path,
            None,
            &[("x-inertia", "true")],
        )
        .await;
        assert_eq!(response.status(), status);
        assert_eq!(response.headers()[header], location);
        assert!(
            center
                .inbox
                .lookup(&sender.owner(), &id)
                .await
                .unwrap()
                .unwrap()
                .read
        );
    }
}

#[laravel::test(app = application)]
async fn push_worker_and_signed_device_survive_subsequent_requests_until_an_account_switch() {
    use inertiaui_notifications::push::{PushConfig, Vapid, WORKER_SCRIPT};
    let (public, private) = Vapid::generate_keys().unwrap();
    let mut center = NotificationCenter::new()
        .with_push(
            PushConfig::new(&public, &private, "mailto:notifications@example.test").unwrap(),
            &[7; 32],
        )
        .unwrap();
    center.config.origin = "https://example.test/".parse().unwrap();
    let app = router(center.clone());
    let owner = Recipient::new("User", 42);
    let response = request(&app, "GET", None, "/push/worker.js", None, &[]).await;
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-cache");
    assert_eq!(
        to_bytes(response.into_body(), 1024 * 1024).await.unwrap(),
        WORKER_SCRIPT
    );
    let input = json!({
        "endpoint":"https://fcm.googleapis.com/fcm/send/browser",
        "keys":{"p256dh":public,"auth":"AAECAwQFBgcICQoLDA0ODw"}
    });
    let r = request(
        &app,
        "POST",
        Some(&owner),
        "/push/subscribe",
        Some(input.clone()),
        &[],
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);
    let set = r.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(set.contains("HttpOnly") && set.contains("Secure"));
    let pair = set.split(';').next().unwrap();
    let hash = pair.split_once('=').unwrap().1;
    let prop = center.shared_prop(&owner, Some(hash)).await.unwrap();
    assert_eq!(prop["push"]["subscribed"], true);
    let user2 = Recipient::new("User", 43);
    assert_eq!(
        center.shared_prop(&user2, Some(hash)).await.unwrap()["push"]["subscribed"],
        false
    );
    let mut invalid_cookie = axum::http::HeaderMap::new();
    invalid_cookie.insert(header::COOKIE, format!("{pair}x").parse().unwrap());
    assert!(
        center
            .device_on_auth_change(&invalid_cookie, None)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        center.shared_prop(&owner, Some(hash)).await.unwrap()["push"]["subscribed"],
        true
    );
    let devices = data(
        request(
            &app,
            "GET",
            Some(&owner),
            "/push/devices",
            None,
            &[("cookie", pair)],
        )
        .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(devices["devices"][0]["current"], true);
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(header::COOKIE, pair.parse().unwrap());
    assert!(
        center
            .device_on_auth_change(&headers, Some(&owner))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        center
            .device_on_auth_change(&headers, Some(&user2))
            .await
            .unwrap()
            .is_some()
    );
    let mut refresh = input;
    refresh["refresh"] = true.into();
    let r = data(
        request(
            &app,
            "POST",
            Some(&owner),
            "/push/subscribe",
            Some(refresh),
            &[("cookie", pair)],
        )
        .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(r, json!({"subscribed":false}));
}

#[laravel::test(app = application)]
async fn team_routes_use_the_authorized_context_and_push_clicks_use_a_stable_path() {
    let center = NotificationCenter::new();
    let mut user = Recipient::new("User", 42);
    user.context = Some("team-a".into());
    let item = center
        .notify(
            &user,
            "Issue",
            &InboxMessage::new("Team issue").context("team-a"),
        )
        .await
        .unwrap()
        .unwrap();
    let id = item["id"].as_str().unwrap();
    let app = inertiaui_notifications::router_at(center.clone(), "/teams/{team}/inbox");
    let share = center
        .shared_prop_at(&user, None, "/teams/a/inbox")
        .await
        .unwrap();
    assert_eq!(share["url"], "/teams/a/inbox");
    for (team, unread) in [("a", 1), ("b", 0)] {
        user.context = Some(format!("team-{team}"));
        let counts = center.counts_for(&user).await.unwrap();
        assert_eq!((counts.unread, counts.unseen), (unread, unread));
        assert_eq!(counts.context, user.context);
        let req = Request::builder()
            .uri(format!("/teams/{team}/inbox/counts"))
            .extension(user.clone())
            .body(Body::empty())
            .unwrap();
        let response = data(app.clone().oneshot(req).await.unwrap(), StatusCode::OK).await;
        let wire = &response["counts"];
        assert!(wire["revision"].is_i64());
        assert_eq!(
            wire,
            &json!({
                "unread": counts.unread, "unseen": counts.unseen, "categories": counts.categories,
                "latest": counts.latest.map(|time| time.to_string()),
                "latestIds": counts.latest_ids, "context": counts.context,
                "revision": wire["revision"],
            })
        );
    }
    let click = request(&app, "GET", Some(&user), &format!("/{id}/open"), None, &[]).await;
    assert_eq!(click.status(), StatusCode::FOUND);
    assert!(
        center
            .inbox
            .lookup(&user.owner(), id)
            .await
            .unwrap()
            .unwrap()
            .read
    );
}
