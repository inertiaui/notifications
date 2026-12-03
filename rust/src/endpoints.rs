use std::collections::HashMap;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{FromRequestParts, Path, Query, State, rejection::QueryRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use jiff::Timestamp;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    CenterError, NotificationCenter, Recipient,
    inbox::{InboxScope, ListOptions, Mutation},
    preferences::{PreferenceError, PreferenceUpdate},
    push::PushError,
};

mod devices;

type Params = HashMap<String, String>;
type ApiResult = Result<Json<Value>, ApiError>;

pub(super) enum ApiError {
    Unauthorized,
    Missing,
    MediaType,
    Invalid(String, String),
    Internal(CenterError),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, body) = match self {
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                json!({"message":"Unauthenticated."}),
            ),
            Self::Missing => (StatusCode::NOT_FOUND, json!({"message":"Not found."})),
            Self::MediaType => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                json!({"message":"Expected application/json."}),
            ),
            Self::Invalid(field, message) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message":message,"errors":{(field):[message]}}),
            ),
            Self::Internal(error) => {
                tracing::error!(error = %error, "notification center request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({"message":"Notification center unavailable."}),
                )
            }
        };
        (status, Json(body)).into_response()
    }
}

impl From<CenterError> for ApiError {
    fn from(error: CenterError) -> Self {
        match error {
            CenterError::Invalid(msg) => Self::Invalid("action".into(), msg),
            CenterError::Database(error) => match error.downcast_ref::<crate::inbox::Invalid>() {
                Some(invalid) => Self::Invalid("action".into(), invalid.0.clone()),
                None => Self::Internal(CenterError::Database(error)),
            },
            CenterError::Preferences(PreferenceError::Invalid { field, message }) => {
                Self::Invalid(field, message)
            }
            CenterError::Push(PushError::Validation(field, msg)) => {
                Self::Invalid(field.into(), msg.into())
            }
            other => Self::Internal(other),
        }
    }
}

impl From<laravel::Error> for ApiError {
    fn from(error: laravel::Error) -> Self {
        CenterError::from(error).into()
    }
}
impl From<PreferenceError> for ApiError {
    fn from(error: PreferenceError) -> Self {
        CenterError::from(error).into()
    }
}
impl From<PushError> for ApiError {
    fn from(error: PushError) -> Self {
        CenterError::from(error).into()
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Recipient {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Response> {
        parts
            .extensions
            .get::<Recipient>()
            .cloned()
            .ok_or_else(|| ApiError::Unauthorized.into_response())
    }
}

/// Merge into the application's router inside its session and CSRF middleware.
/// All routes except the enabled service worker require a trusted Recipient extension.
pub fn router(center: NotificationCenter) -> Router {
    let path = center.config.route_prefix().to_owned();
    router_at(center, &path)
}

/// Mount the inbox under a route such as "/teams/{team}/notifications". Push clicks and
/// the service worker retain stable URLs at the configured application-wide prefix.
/// The application resolves and authorizes the team before inserting the Recipient.
pub fn router_at(center: NotificationCenter, path: &str) -> Router {
    let endpoints = Router::new()
        .route("/", get(index))
        .route("/counts", get(counts))
        .route("/seen/items", post(seen_items))
        .route("/preferences", get(preferences).post(update_preferences))
        .route("/push/subscribe", post(devices::subscribe))
        .route("/push/unsubscribe", post(devices::unsubscribe))
        .route("/push/devices", get(devices::list))
        .route("/push/devices/{device}/delete", post(devices::remove))
        .route("/{id}/{action}", post(item_action))
        .route("/{key}", get(show).post(collection_action));
    let mount = path.trim_end_matches('/');
    let scoped = if mount.is_empty() {
        endpoints
    } else {
        Router::new()
            .route(&format!("{mount}/"), get(index))
            .nest(mount, endpoints)
    };
    let prefix = center.config.route_prefix();
    scoped
        .route(&format!("{prefix}/push/worker.js"), get(devices::worker))
        .route(&format!("{prefix}/{{id}}/open"), get(open))
        .layer(axum::middleware::map_response(
            |mut response: Response| async move {
                response
                    .headers_mut()
                    .entry(header::CACHE_CONTROL)
                    .or_insert(HeaderValue::from_static("private, no-store"));
                response
            },
        ))
        .with_state(center)
}

fn invalid(field: &str, message: impl Into<String>) -> ApiError {
    ApiError::Invalid(field.into(), message.into())
}

fn require_json(headers: &HeaderMap) -> Result<(), ApiError> {
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or("")
        .trim();
    if mime.eq_ignore_ascii_case("application/json") {
        Ok(())
    } else {
        Err(ApiError::MediaType)
    }
}

fn parse<T: DeserializeOwned>(headers: &HeaderMap, bytes: &Bytes) -> Result<T, ApiError> {
    require_json(headers)?;
    let input = if bytes.is_empty() {
        &b"{}"[..]
    } else {
        bytes.as_ref()
    };
    let mut decoder = serde_json::Deserializer::from_slice(input);
    let parsed = serde_path_to_error::deserialize(&mut decoder).map_err(|error| {
        let path = error.path().to_string();
        invalid(
            if path == "." { "request" } else { &path },
            error.inner().to_string(),
        )
    })?;
    decoder
        .end()
        .map_err(|error| invalid("request", error.to_string()))?;
    Ok(parsed)
}

fn uuid_param<'a>(params: &'a Params, key: &str) -> Result<&'a str, ApiError> {
    let id = params.get(key).ok_or(ApiError::Missing)?;
    if id.len() == 36 && Uuid::try_parse(id).is_ok() {
        Ok(id)
    } else {
        Err(ApiError::Missing)
    }
}

fn validate_ids(ids: &[String], limit: usize, allow_empty: bool) -> Result<(), ApiError> {
    if (!allow_empty && ids.is_empty())
        || ids.len() > limit
        || ids
            .iter()
            .any(|id| id.len() != 36 || Uuid::try_parse(id).is_err())
    {
        Err(invalid(
            "ids",
            format!("Expected up to {limit} notification UUIDs."),
        ))
    } else {
        Ok(())
    }
}

fn future(value: Option<Timestamp>) -> Result<Timestamp, ApiError> {
    value
        .filter(|until| *until > Timestamp::now())
        .ok_or_else(|| invalid("until", "Expected a future timestamp."))
}

#[derive(Default, Deserialize)]
struct ListRequest {
    filter: Option<String>,
    category: Option<String>,
    cursor: Option<String>,
    per_page: Option<u32>,
}

async fn index(
    State(center): State<NotificationCenter>,
    user: Recipient,
    query: Result<Query<ListRequest>, QueryRejection>,
) -> ApiResult {
    let Query(query) = query.map_err(|e| invalid("query", e.body_text()))?;
    let filter = query.filter.as_deref().unwrap_or("all");
    let mut options = ListOptions::from_query(&center.config, filter, query.category, query.cursor);
    if options.filter != filter {
        return Err(invalid("filter", "Unknown inbox filter."));
    }
    options.per_page = query.per_page.unwrap_or(options.per_page);
    if !(1..=100).contains(&options.per_page) {
        return Err(invalid("per_page", "Expected a page size from 1 to 100."));
    }
    let scope = center.scope(&user).await?;
    Ok(Json(center.inbox.page(&scope, &options).await?))
}

async fn counts(State(center): State<NotificationCenter>, user: Recipient) -> ApiResult {
    Ok(Json(json!({"counts":center.counts_for(&user).await?})))
}

async fn show(
    State(center): State<NotificationCenter>,
    user: Recipient,
    Path(params): Path<Params>,
) -> ApiResult {
    let id = uuid_param(&params, "key")?;
    let scope = center.scope(&user).await?;
    let counts = center.inbox.summary(&scope).await?;
    let item = center
        .inbox
        .find(&scope, id)
        .await?
        .ok_or(ApiError::Missing)?;
    Ok(Json(json!({"item": item, "counts": counts})))
}

async fn changed(
    center: &NotificationCenter,
    user: &Recipient,
    scope: &InboxScope,
    headers: &HeaderMap,
    change: Value,
) -> ApiResult {
    Ok(Json(
        center
            .changed(user, scope, socket_id(headers), &change)
            .await?,
    ))
}

fn socket_id(headers: &HeaderMap) -> Option<&str> {
    headers.get("x-socket-id").and_then(|v| v.to_str().ok())
}

fn offered(center: &NotificationCenter, action: &str) -> Result<(), ApiError> {
    let required = match action {
        "archive" | "unarchive" => "archive",
        "snooze" | "unsnooze" => "snooze",
        "mute" | "unmute" => "mute",
        "delete" => "delete",
        _ => return Ok(()),
    };
    center
        .config
        .offers(required)
        .then_some(())
        .ok_or(ApiError::Missing)
}

fn mutation(action: &str, until: Option<Timestamp>) -> Result<Mutation, ApiError> {
    Ok(match action {
        "read" => Mutation::Read,
        "unread" => Mutation::Unread,
        "seen" => Mutation::Seen,
        "archive" => Mutation::Archive,
        "unarchive" => Mutation::Unarchive,
        "snooze" => Mutation::Snooze(future(until)?.as_second()),
        "unsnooze" => Mutation::Unsnooze,
        "delete" => Mutation::Delete,
        _ => return Err(invalid("action", "Unknown batch action.")),
    })
}

#[derive(Deserialize, Default)]
struct ItemRequest {
    action: Option<usize>,
    until: Option<Timestamp>,
}

async fn item_action(
    State(center): State<NotificationCenter>,
    user: Recipient,
    Path(params): Path<Params>,
    headers: HeaderMap,
    bytes: Bytes,
) -> ApiResult {
    let id = uuid_param(&params, "id")?;
    let action = params["action"].as_str();
    offered(&center, action)?;
    let request: ItemRequest = parse(&headers, &bytes)?;
    let op = match action {
        "complete" => Mutation::Complete(
            request
                .action
                .ok_or_else(|| invalid("action", "Expected an action index."))?,
        ),
        "mute" => Mutation::Mute,
        "unmute" => Mutation::Unmute,
        "read" | "unread" | "archive" | "unarchive" | "snooze" | "unsnooze" | "delete" => {
            mutation(action, request.until)?
        }
        _ => return Err(ApiError::Missing),
    };
    let scope = center.scope(&user).await?;
    let change = center
        .inbox
        .mutate(&scope, id, op)
        .await?
        .ok_or(ApiError::Missing)?;
    changed(&center, &user, &scope, &headers, change).await
}

#[derive(Deserialize, Default)]
struct BulkRequest {
    before: Option<Timestamp>,
    ids: Option<Vec<String>>,
    category: Option<String>,
    #[serde(default)]
    read: bool,
}

#[derive(Deserialize)]
struct BatchRequest {
    action: String,
    ids: Vec<String>,
    until: Option<Timestamp>,
}
#[derive(Deserialize)]
struct SeenRequest {
    ids: Vec<String>,
}

async fn seen_items(
    State(center): State<NotificationCenter>,
    user: Recipient,
    headers: HeaderMap,
    bytes: Bytes,
) -> ApiResult {
    let request: SeenRequest = parse(&headers, &bytes)?;
    validate_ids(&request.ids, 100, false)?;
    let scope = center.scope(&user).await?;
    let change = center
        .inbox
        .batch(&scope, &request.ids, Mutation::Seen)
        .await?;
    changed(&center, &user, &scope, &headers, change).await
}

async fn collection_action(
    State(center): State<NotificationCenter>,
    user: Recipient,
    Path(params): Path<Params>,
    headers: HeaderMap,
    bytes: Bytes,
) -> ApiResult {
    let action = params["key"].as_str();
    let scope = center.scope(&user).await?;
    let change = match action {
        "seen" | "read" | "archive" => {
            offered(&center, action)?;
            let req: BulkRequest = parse(&headers, &bytes)?;
            if let Some(ids) = &req.ids {
                validate_ids(ids, 1000, true)?;
            }
            let ids = req.before.and(req.ids.as_deref());
            center
                .inbox
                .bulk(
                    &scope,
                    mutation(action, None)?,
                    req.before.unwrap_or_else(Timestamp::now).as_second(),
                    ids,
                    req.category.as_deref(),
                    req.read && action == "archive",
                )
                .await?
        }
        "batch" if center.config.selectable => {
            // Gate disabled actions even when the remaining fields fail validation.
            let value: Value = parse(&headers, &bytes)?;
            if let Some(action) = value.get("action").and_then(Value::as_str) {
                offered(&center, action)?;
            }
            let req: BatchRequest =
                serde_json::from_value(value).map_err(|e| invalid("request", e.to_string()))?;
            validate_ids(&req.ids, 100, false)?;
            center
                .inbox
                .batch(&scope, &req.ids, mutation(&req.action, req.until)?)
                .await?
        }
        "pause" | "resume" if center.config.preferences.pause_enabled => {
            let req: ItemRequest = parse(&headers, &bytes)?;
            let cfg = &center.config.preferences;
            let now = Timestamp::now();
            let prefs = if action == "pause" {
                center
                    .preferences
                    .pause(&scope.owner, cfg, future(req.until)?, now)
                    .await?
            } else {
                center.preferences.resume(&scope.owner, cfg, now).await?
            };
            json!({"kind":"pause","until":prefs.paused_until(cfg,now)})
        }
        _ => return Err(ApiError::Missing),
    };
    changed(&center, &user, &scope, &headers, change).await
}

async fn preferences(State(center): State<NotificationCenter>, user: Recipient) -> ApiResult {
    Ok(Json(center.preferences_for(&user).get().await?.listing()))
}

async fn update_preferences(
    State(center): State<NotificationCenter>,
    user: Recipient,
    headers: HeaderMap,
    bytes: Bytes,
) -> ApiResult {
    let req: PreferenceUpdate = parse(&headers, &bytes)?;
    if !req.has_choices() {
        return Err(invalid(
            "preferences",
            "At least one preference choice is required.",
        ));
    }
    Ok(Json(
        center.preferences_for(&user).update(req).await?.listing(),
    ))
}

async fn open(
    State(center): State<NotificationCenter>,
    user: Recipient,
    Path(params): Path<Params>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let id = uuid_param(&params, "id")?;
    let item = center
        .read_notification(&user, id, socket_id(&headers))
        .await?
        .ok_or(ApiError::Missing)?;
    let base = &center.config.origin;
    let target = item
        .url
        .as_deref()
        .and_then(|v| base.join(v).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https" | "mailto" | "tel"));
    let external = target
        .as_ref()
        .is_some_and(|url| url.origin() != base.origin());
    let location = target.as_ref().map_or("/", |url| url.as_str());
    let value = HeaderValue::from_str(location).unwrap_or_else(|_| HeaderValue::from_static("/"));
    if external && headers.contains_key("x-inertia") {
        Ok((StatusCode::CONFLICT, [("x-inertia-location", value)]).into_response())
    } else {
        Ok((StatusCode::FOUND, [(header::LOCATION, value)]).into_response())
    }
}
