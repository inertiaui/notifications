use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::middleware::{self, Next};
use axum::response::{Redirect, Response};
use axum::routing::get;
use axum::{Json, Router};
use http::{HeaderMap, StatusCode};
use inertiaui_notifications_core::toast::*;
use serde_json::{Value, json};
use tower::ServiceExt;

fn fields<const N: usize>(entries: [(&str, Value); N]) -> Replacements {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

fn fixture_toast() -> Toast {
    Toast::info("Sophie asked to join Acme")
        .id("join-request-7")
        .description("She signed up with sophie@acme.test.")
        .action(("View profile", "/users/sophie"))
        .action(
            ToastAction::new("Copy email")
                .event("copy-email", json!({"email": "sophie@acme.test"})),
        )
        .action(
            ToastAction::new("Approve")
                .post("/teams/acme/requests/7/approve")
                .result("Approved"),
        )
        .icon("user-plus")
        .image("https://acme.test/avatars/sophie.jpg")
        .dismissible(false)
        .position(ToastPosition::TopCenter)
        .toaster("teams")
        .with_data(fields([("team", json!("Acme"))]))
        .persistent()
}

#[test]
fn shared_php_javascript_fixture_matches_rust_flash() {
    let toast = fixture_toast();
    let mut flash = Value::Null;
    let flashed = FlashedToasts::from_flash(ToastConfig::default(), &flash);
    toast.flash(&flashed).unwrap();
    FlashedToasts::put_into(&mut flash, DEFAULT_FLASH_KEY, flashed.get());
    let fixture: Value =
        serde_json::from_str(include_str!("../../tests/Fixtures/toasts.json")).unwrap();
    assert_eq!(
        flash["inertiaui"]["toasts"][0]["uuid"],
        toast.uuid.to_string()
    );
    flash["inertiaui"]["toasts"][0]["uuid"] = json!("toast-uuid");
    assert_eq!(flash, fixture);
}

#[test]
fn wire_defaults_duration_and_custom_types_match_the_client() {
    let mut toast = Toast::new("Import");
    assert_eq!(
        serde_json::to_value(&toast).unwrap(),
        json!({"uuid":toast.uuid, "title":"Import", "type":"default"})
    );
    assert_ne!(Toast::new("Import").uuid, toast.uuid);
    assert_eq!(toast.uuid.get_version_num(), 4);
    toast = toast
        .kind("import-2".parse().unwrap())
        .without_icon()
        .progress(0.0)
        .with_data(fields([
            ("nested", json!({"id":7})),
            ("role", json!("member")),
        ]))
        .with_data(fields([("role", json!("owner"))]))
        .duration(500)
        .persistent();
    let value = serde_json::to_value(&toast).unwrap();
    assert_eq!(value["type"], "import-2");
    assert_eq!(value["icon"], false);
    assert_eq!(value["progress"], 0.0);
    assert_eq!(value["data"], json!({"nested":{"id":7}, "role":"owner"}));
    assert_eq!(value.get("duration"), Some(&Value::Null));
    let value = serde_json::to_value(toast.duration(0).progress(None)).unwrap();
    assert_eq!(value["duration"], 0);
    assert!(value.get("progress").is_none());
    for name in ["", "2x", "x\n", "Import", "has_space", "é"] {
        assert!(name.parse::<ToastType>().is_err(), "{name:?}");
    }
    assert_eq!("success".parse::<ToastType>().unwrap(), ToastType::Success);
    assert_eq!(
        "bottom-left".parse::<ToastPosition>().unwrap(),
        ToastPosition::BottomLeft
    );
    assert!("middle".parse::<ToastPosition>().is_err());
    assert!(serde_json::to_value(Toast::new("x").progress(f64::NAN)).is_err());
}

#[test]
fn actions_validate_the_final_configuration_and_preserve_visit_options() {
    let action = ToastAction::new("Cancel")
        .delete("/imports/7")
        .data(fields([("id", json!(7))]))
        .only(["imports"])
        .preserve_scroll(true)
        .preserve_state(false)
        .keep_open()
        .alt_text("Use Imports");
    assert_eq!(
        serde_json::to_value(&action).unwrap(),
        json!({
            "label":"Cancel", "href":"/imports/7", "method":"delete", "data":{"id":7},
            "visit":{"only":["imports"], "preserveScroll":true, "preserveState":false},
            "keepOpen":true, "altText":"Use Imports"
        })
    );
    assert!(serde_json::to_value(action.clone().open_url_in_new_tab()).is_err());
    assert!(serde_json::to_value(ToastAction::new("Missing")).is_err());
    for visit in ["post", "put", "patch", "delete"] {
        let with = |action: ToastAction| match visit {
            "post" => action.post("/"),
            "put" => action.put("/"),
            "patch" => action.patch("/"),
            _ => action.delete("/"),
        };
        assert_eq!(
            serde_json::to_value(with(ToastAction::new("Mutate"))).unwrap()["method"],
            visit
        );
        assert!(serde_json::to_value(with(ToastAction::new("Mutate").external())).is_err());
        assert!(serde_json::to_value(with(ToastAction::new("Mutate")).external()).is_err());
        assert!(
            serde_json::to_value(with(ToastAction::new("Mutate")).open_url_in_new_tab()).is_err()
        );
    }
    let download = action.url("/file").external().open_url_in_new_tab();
    let value = serde_json::to_value(download).unwrap();
    assert!(value.get("data").is_none() && value.get("method").is_none());
    assert_eq!(
        (value["external"].as_bool(), value["newTab"].as_bool()),
        (Some(true), Some(true))
    );
}

#[test]
fn defaults_translation_and_recorder_are_scoped_and_capture_delivery() {
    let fake = ToastFake::default();
    let config = ToastConfig::default()
        .configure_using(|t| t.duration(9000))
        .configure_using(|t| t.position(ToastPosition::TopRight))
        .record_with(fake.clone())
        .translator(|key, values| format!("{key} {}", values["n"]));
    let text = |key| translated(key, [("n", 7)]);
    let action = ToastAction::new(text("View"))
        .url("/")
        .alt_text(text("Elsewhere"))
        .result(text("Done"));
    let message = inertiaui_notifications_core::InboxMessage::new("welcome")
        .body("Due in :days days")
        .body_param("days", 3)
        .try_action(action.clone())
        .unwrap();
    assert_eq!(message.body_replace["days"], 3);
    assert_eq!(message.actions, vec![action.to_inbox().unwrap()]);
    assert!(
        message
            .try_action(ToastAction::new("Missing destination"))
            .is_err()
    );
    let stored = action.to_inbox().unwrap();
    assert_eq!(stored["label"], "View");
    assert_eq!(
        stored["translate"],
        json!({"label":{"n":7},"altText":{"n":7},"result":{"n":7}})
    );
    let t = config
        .make(text("Saved"), ToastType::Info)
        .description(text("Invoice"))
        .action(action);
    let flash = FlashedToasts::from_flash(config.clone(), &Value::Null);
    t.flash(&flash).unwrap();
    let mut changed = t.clone();
    changed.actions.clear();
    let sent = &fake.flashed()[0];
    assert_eq!(sent["duration"], 9000);
    assert_eq!(sent["position"], "top-right");
    assert_eq!(sent["title"], "Saved 7");
    assert_eq!(sent["description"], "Invoice 7");
    assert_eq!(
        sent["actions"][0],
        json!({"label":"View 7","href":"/","altText":"Elsewhere 7","result":"Done 7"})
    );
    assert_eq!(
        t.to_value(&config.without_translation()).unwrap()["title"],
        "Saved"
    );
    let literal = Toast::new(ToastText::new(
        ":Name :NAME :name_two",
        fields([("name", json!("alice")), ("name_two", json!(":name"))]),
    ));
    assert_eq!(
        serde_json::to_value(literal).unwrap()["title"],
        "Alice ALICE :name"
    );
    assert_eq!(flash.get(), fake.flashed());
    fake.assert_flashed("Saved 7");
    fake.assert_not_flashed("Invoice");
    Toast::new("stateless")
        .flash(&FlashedToasts::default())
        .unwrap();
}

#[test]
fn header_appends_atomic_ascii_json_with_no_base64_or_body_changes() {
    let mut headers = HeaderMap::new();
    headers.insert(TOASTS_HEADER, r#"[7,{"title":"first"}]"#.parse().unwrap());
    let text = "Título — 📣\r\n\t\"\\\u{7f}";
    ToastHeader::add(&mut headers, [Toast::success(text)]).unwrap();
    let raw = headers[TOASTS_HEADER].to_str().unwrap();
    assert!(raw.contains("\\u2014") && raw.contains("\\ud83d\\udce3"));
    let values = ToastHeader::get(&headers);
    assert_eq!(values.len(), 2);
    assert_eq!(values[0]["title"], "first");
    assert_eq!(values[1]["title"], text);
    let previous = headers.clone();
    assert!(
        ToastHeader::add(
            &mut headers,
            [
                Toast::info("ok"),
                Toast::info("bad").action(ToastAction::new("No target"))
            ]
        )
        .is_err()
    );
    assert_eq!(headers, previous);
    headers.insert(TOASTS_HEADER, "malformed".parse().unwrap());
    ToastHeader::add(&mut headers, std::iter::empty::<Toast>()).unwrap();
    assert_eq!(headers[TOASTS_HEADER], "malformed");
    ToastHeader::add(&mut headers, ["New"]).unwrap();
    assert_eq!(ToastHeader::get(&headers)[0]["title"], "New");
}

#[test]
fn flash_edits_only_its_configured_bag_and_prunes_empty_values() {
    let mut root =
        json!({"banner":"welcome","app":{"theme":"dark","toasts":[false,{"title":"Old"}]}});
    let flash = FlashedToasts::from_flash(ToastConfig::default().flash_key("app"), &root);
    Toast::info("Next").flash(&flash).unwrap();
    assert_eq!(flash.get().len(), 2);
    let native = flash.bag(fields([("notice", json!("ok"))]));
    assert_eq!(
        native,
        json!({"theme":"dark","notice":"ok","toasts":flash.get()})
    );
    flash.put(vec![]);
    FlashedToasts::put_into(&mut root, "app", flash.get());
    assert_eq!(root, json!({"banner":"welcome","app":{"theme":"dark"}}));
    root["app"] = json!("unexpected");
    FlashedToasts::put_into(&mut root, "app", vec![json!({"title":"Saved"})]);
    assert_eq!(root["app"]["toasts"][0]["title"], "Saved");
    FlashedToasts::put_into(&mut root, "app", vec![]);
    assert_eq!(root, json!({"banner":"welcome"}));
}

#[derive(Clone, Default)]
struct Session(Arc<Mutex<Option<Value>>>);
impl Session {
    fn read(&self) -> Option<Value> {
        self.0.lock().unwrap().clone()
    }
    fn write(&self, value: Option<Value>) {
        *self.0.lock().unwrap() = value;
    }
}

#[derive(Clone)]
struct Page;

async fn page(flash: FlashedToasts) -> Result<Response, ToastError> {
    Toast::info("On page").flash(&flash)?;
    let mut response = Response::default();
    response.extensions_mut().insert(Page);
    Ok(response)
}

async fn api(flash: FlashedToasts) -> Result<Response, ToastError> {
    Toast::info("current").flash(&flash)?;
    (StatusCode::CONFLICT, Json(json!({"ok":false}))).with_toasts(["explicit"])
}

// Exercise the router against a session adapter that ages incoming flash and preserves
// response extensions as inertia-laravel-rust does. The session is a request extension.
async fn adapter(req: Request, next: Next) -> Response {
    let session = req.extensions().get::<Session>().cloned();
    let inertia = req.headers().contains_key("x-inertia");
    let mut response = next.run(req).await;
    if response.extensions_mut().remove::<Page>().is_some() {
        let mut body = json!({"component":"Page"});
        if let Some(flash) = session.as_ref().and_then(Session::read) {
            body["flash"] = flash;
        }
        *response.body_mut() = Body::from(body.to_string());
        if inertia {
            response
                .headers_mut()
                .insert("x-inertia", "true".parse().unwrap());
        }
    }
    if !response.status().is_redirection()
        && let Some(s) = session
    {
        s.write(None);
    }
    response
}

fn app() -> Router {
    let routes = Router::new()
        .route("/page", get(page))
        .route("/api", get(api))
        .route("/read", get(|| async { "unchanged" }))
        .route(
            "/save",
            get(|flash: FlashedToasts| async move {
                Redirect::to("/page")
                    .toast(&flash, Toast::success("redirected"))
                    .unwrap()
            }),
        )
        .route(
            "/location",
            get(|| async { (StatusCode::CONFLICT, [("x-inertia-location", "/page")]) }),
        )
        .route(
            "/fragment",
            get(|| async { (StatusCode::CONFLICT, [("x-inertia-redirect", "/page#top")]) }),
        )
        .route(
            "/manual",
            get(|| async { StatusCode::NO_CONTENT.with_toasts(["manual"]) }),
        );
    ToastMiddleware::new(
        |s: Session| async move { s.read() },
        |s: Session, value| async move { s.write(value) },
    )
    .config(ToastConfig::default().flash_key("app"))
    .router(
        routes,
        |r| r.layer(middleware::from_fn(adapter)),
        |r| r.extensions().get::<Page>().is_some(),
    )
}

async fn request(
    app: &Router,
    path: &str,
    session: Option<&Session>,
    accepts: bool,
    inertia: bool,
) -> Response {
    let mut req = Request::builder().uri(path);
    if accepts {
        req = req.header(TOASTS_HEADER, "0");
    }
    if inertia {
        req = req.header("x-inertia", "true");
    }
    if let Some(s) = session {
        req = req.extension(s.clone());
    }
    app.clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn json_body(response: Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
}

fn titles(toasts: &[Value]) -> Vec<&str> {
    toasts
        .iter()
        .map(|t| t["title"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn negotiated_headers_move_old_and_new_toasts_once_while_other_flash_expires() {
    let app = app();
    let session = Session::default();
    session.write(Some(
        json!({"banner":"welcome","app":{"theme":"dark","toasts":[{"title":"old"}]}}),
    ));
    let response = request(&app, "/api", Some(&session), true, false).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        titles(&ToastHeader::get(response.headers())),
        ["explicit", "old", "current"]
    );
    assert_eq!(json_body(response).await, json!({"ok":false}));
    assert!(session.read().is_none());
    let response = request(&app, "/read", Some(&session), true, false).await;
    assert!(!response.headers().contains_key(TOASTS_HEADER));
}

#[tokio::test]
async fn navigation_carries_toasts_until_the_rendered_html_or_json_page() {
    for inertia in [false, true] {
        let app = app();
        let session = Session::default();
        for path in ["/save", "/fragment", "/location"] {
            let response = request(&app, path, Some(&session), true, true).await;
            assert!(!response.headers().contains_key(TOASTS_HEADER), "{path}");
            assert_eq!(
                session.read().unwrap()["app"]["toasts"][0]["title"],
                "redirected"
            );
        }
        let response = request(&app, "/page", Some(&session), true, inertia).await;
        assert!(!response.headers().contains_key(TOASTS_HEADER));
        let page = json_body(response).await;
        assert_eq!(
            titles(page["flash"]["app"]["toasts"].as_array().unwrap()),
            ["redirected", "On page"]
        );
        assert!(session.read().is_none());
    }
}

#[tokio::test]
async fn plain_requests_queue_for_the_next_page_and_stateless_responses_can_send_explicit_toasts() {
    let app = app();
    let session = Session::default();
    let response = request(&app, "/api", Some(&session), false, false).await;
    assert_eq!(titles(&ToastHeader::get(response.headers())), ["explicit"]);
    assert_eq!(
        session.read().unwrap()["app"]["toasts"][0]["title"],
        "current"
    );
    let response = request(&app, "/read", Some(&session), true, false).await;
    assert_eq!(titles(&ToastHeader::get(response.headers())), ["current"]);
    let response = request(&app, "/api", None, true, false).await;
    assert_eq!(titles(&ToastHeader::get(response.headers())), ["explicit"]);
    let response = request(&app, "/manual", None, false, false).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(titles(&ToastHeader::get(response.headers())), ["manual"]);
}

#[test]
fn inbox_delivery_uses_localized_content_and_the_realtime_toast_id() {
    let fake = ToastFake::default();
    let config = ToastConfig::default()
        .record_with(fake.clone())
        .configure_using(|t| {
            t.duration(9000)
                .icon("default")
                .image("/default")
                .action(("Default", "/"))
        })
        .translator(|_, _| panic!("the inbox content is already localized"));
    let flashed = FlashedToasts::from_flash(config, &Value::Null);
    let mut item = json!({"id":"stored-row","toast":"invoice-paid","title":"Factuur betaald","body":"Via iDEAL",
        "icon":"receipt","image":"/invoice","actor":{"avatar":"/sophie"},"url":"/invoices/7","actions":[]});
    flashed
        .flash_inbox_item(&item, &|key| match key {
            "View" => "Bekijk".into(),
            "Also in your notifications." => "Ook in je meldingen.".into(),
            _ => panic!("unexpected translation key {key}"),
        })
        .unwrap();
    let first = &flashed.get()[0];
    assert_eq!(first["id"], "inertiaui-inbox-stored-row");
    assert_eq!(first["type"], "invoice-paid");
    assert_eq!(first["title"], "Factuur betaald");
    assert_eq!(first["description"], "Via iDEAL");
    assert_eq!(first["icon"], "receipt");
    assert_eq!(first["image"], "/sophie");
    assert_eq!(first["duration"], 9000);
    assert_eq!(
        first["actions"],
        json!([{"label":"Bekijk","href":"/invoices/7","altText":"Ook in je meldingen."}])
    );
    item["body"] = Value::Null;
    item["actor"] = Value::Null;
    item["icon"] = Value::Null;
    item["actions"] =
        json!([{"label":"Terugbetalen","href":"/refund","method":"post","result":"Terugbetaald"}]);
    flashed
        .flash_inbox_item(&item, &|_| panic!("no implicit link"))
        .unwrap();
    let second = &flashed.get()[1];
    assert_eq!(second["actions"], item["actions"]);
    for key in ["description", "icon", "image"] {
        assert!(second.get(key).is_none());
    }
    assert_eq!(second["id"], first["id"]);
    assert_ne!(second["uuid"], first["uuid"]);
    item["toast"] = Value::Null;
    flashed.flash_inbox_item(&item, &str::to_owned).unwrap();
    assert_eq!(fake.flashed(), flashed.get());
    assert_eq!(fake.flashed().len(), 2);
}
