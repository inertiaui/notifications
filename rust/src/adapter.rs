//! The Laravel Rust service provider, the Inertia middleware and the inbox notification channel.

use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use crate::store::KeyChange;
use crate::toast::{FlashedToasts, SESSION_FLASH_KEY, ToastConfig, ToastMiddleware};
use crate::{Broadcast, CenterConfig, InboxCounts, InboxMessage, NotificationCenter, Recipient};
use axum::extract::Request as AxumRequest;
use laravel::auth::{Auth, Authenticatable, Authenticated};
use laravel::config::{Config, Env};
use laravel::console::{Console, command};
use laravel::container::{Container, Inject, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::{IntoMiddleware, Request, Response, layer};
use laravel::inertia::{self, Prop};
use laravel::notification::{self, Receives};
use laravel::session::Session;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::SqlitePool;
use tower::ServiceExt;

mod announcement;
mod page;
mod push;
mod toast;
pub use announcement::Announcement;
pub use page::{InboxPage, scroll};
pub use push::PushDevice;
pub use toast::Toast;

/// An application's `Receives<Inbox>` implementation supplies the same recipient to its
/// authenticated HTTP requests, Inertia pages, private channel grants and notification sends.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InboxRoute(#[serde(with = "StoredRecipient")] pub Recipient);

impl InboxRoute {
    /// Route to a Laravel model using the same morph type and identifier as the session guard.
    #[cfg(feature = "database-sqlite")]
    pub fn for_model<U: laravel::model::Model + Authenticatable>(user: &U) -> Self
    where
        U::Id: std::fmt::Display,
    {
        Self(Recipient::new(U::META.morph, user.auth_id()))
    }

    /// Scope the inbox to a trusted team or tenant.
    #[must_use]
    pub fn context(mut self, context: impl Into<String>) -> Self {
        self.0.context = Some(context.into());
        self
    }

    /// Include announcements for an audience this recipient belongs to.
    #[must_use]
    pub fn audience(mut self, audience: impl Into<String>) -> Self {
        self.0.audiences.push(audience.into());
        self
    }
}

// Laravel's queue serializes the route with each delivery. A translator is executable code.
// Synchronous sends and HTTP requests keep the application's translator. A worker uses the
// default translator for the delivery; subsequent inbox reads translate for the current user.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Recipient")]
struct StoredRecipient {
    kind: String,
    id: String,
    context: Option<String>,
    audiences: Vec<String>,
    broadcast_channel: Option<String>,
    locale: Option<String>,
    #[serde(skip, default = "default_translator")]
    translate: Arc<dyn Fn(&str) -> String + Send + Sync>,
}

fn default_translator() -> Arc<dyn Fn(&str) -> String + Send + Sync> {
    Arc::new(str::to_owned)
}

/// `id` identifies this delivery across retries. Construct it when building the notification.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InboxDelivery {
    /// The delivery UUID, which deduplicates retries.
    pub id: String,
    /// The notification type, such as `InvoicePaid`.
    pub kind: String,
    /// The message to store in the recipient's inbox.
    pub message: InboxMessage,
}

impl InboxDelivery {
    /// Create the delivery before Laravel serializes its queued job, so job retries reuse its UUID.
    pub fn new(kind: impl Into<String>, message: InboxMessage) -> Self {
        Self::with_id(laravel::str::uuid().to_string(), kind, message)
    }

    /// Reuse an application's delivery UUID across separately dispatched notifications.
    pub fn with_id(id: impl Into<String>, kind: impl Into<String>, message: InboxMessage) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            message,
        }
    }
}

/// The inbox notification channel, `inertia-notifications.inbox`. Users implement
/// `Receives<Inbox>` to supply their [`InboxRoute`].
#[derive(Clone, Copy, Debug)]
pub struct Inbox;

impl Inbox {
    /// Count items visible through the user's inbox route. A user without a route receives a 403.
    pub async fn counts(user: &impl Receives<Inbox>) -> laravel::Result<InboxCounts> {
        let route = user.route().ok_or_else(|| laravel::abort(403))?;
        let center = laravel::resolve::<NotificationCenter>().await?;
        Ok(center.counts_for(&route.0).await?)
    }

    /// Replace the message of every user's notification with this `key()` or `once()` key, and
    /// return how many notifications changed. The notifications keep their state, place in the
    /// list, category, group and context. With `broadcast_changes` on, open panels and toasts show
    /// the new message right away.
    ///
    /// The broadcast reaches each user on the default private channel of their model. To reach an
    /// inbox route with its own channel, context or locale, use [`Inbox::update_for`].
    pub async fn update(key: impl AsRef<str>, message: InboxMessage) -> laravel::Result<u64> {
        change_by_key(None, key.as_ref(), KeyChange::Update(&message)).await
    }

    /// Replace the message of the user's notifications with this key. A user without an inbox
    /// route has none to change.
    pub async fn update_for(
        user: &impl Receives<Inbox>,
        key: impl AsRef<str>,
        message: InboxMessage,
    ) -> laravel::Result<u64> {
        let Some(route) = user.route() else {
            return Ok(0);
        };
        change_by_key(Some(&route.0), key.as_ref(), KeyChange::Update(&message)).await
    }

    /// Delete every user's notification with this key for good, and return how many were
    /// deleted. Mail that was already sent stays sent. The broadcast reaches each user as
    /// [`Inbox::update`] describes.
    pub async fn retract(key: impl AsRef<str>) -> laravel::Result<u64> {
        change_by_key(None, key.as_ref(), KeyChange::Retract).await
    }

    /// Delete the user's notifications with this key for good.
    pub async fn retract_for(
        user: &impl Receives<Inbox>,
        key: impl AsRef<str>,
    ) -> laravel::Result<u64> {
        let Some(route) = user.route() else {
            return Ok(0);
        };
        change_by_key(Some(&route.0), key.as_ref(), KeyChange::Retract).await
    }
}

async fn change_by_key(
    recipient: Option<&Recipient>,
    key: &str,
    change: KeyChange<'_>,
) -> laravel::Result<u64> {
    let center = laravel::resolve::<NotificationCenter>().await?;
    Ok(center.change_by_key(recipient, key, change).await?)
}

type RequestInbox = Pin<Box<dyn Future<Output = laravel::Result<axum::http::Extensions>> + Send>>;
tokio::task_local! {
    static REQUEST_INBOX: Box<dyn Fn() -> RequestInbox + Send + Sync>;
}

#[notification::channel(name = "inertia-notifications.inbox")]
impl Inbox {
    async fn send(route: InboxRoute, delivery: InboxDelivery) -> laravel::Result<()> {
        let center = laravel::resolve::<NotificationCenter>().await?;
        // A sync queue can run a job on this same Tokio task, in a fresh Laravel job context.
        let request = laravel::context::Context::current()
            .filter(|context| context.is_request())
            .and_then(|_| REQUEST_INBOX.try_with(|current| current()).ok());
        match request {
            Some(request) => {
                center
                    .deliver_in_request(
                        &route.0,
                        &delivery.id,
                        &delivery.kind,
                        &delivery.message,
                        &request.await?,
                    )
                    .await?
            }
            None => {
                center
                    .deliver(&route.0, &delivery.id, &delivery.kind, &delivery.message)
                    .await?
            }
        };
        Ok(())
    }
}

#[derive(Clone, Debug)]
enum CenterSource {
    RegisteredPool,
    #[cfg(feature = "database-sqlite")]
    AppDatabase,
    #[cfg(feature = "database-postgres")]
    AppPostgres,
    Configured(Box<NotificationCenter>),
}

/// Serve the inbox using the application's SQLite or PostgreSQL connection, a registered pool, or
/// a prepared center.
pub struct Notifications<U> {
    source: CenterSource,
    user: PhantomData<fn() -> U>,
}

impl<U> std::fmt::Debug for Notifications<U> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Notifications")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

impl<U> Notifications<U> {
    /// Use the writer pool of Laravel's default SQLite connection.
    #[cfg(feature = "database-sqlite")]
    pub fn sqlite() -> Self {
        Self {
            source: CenterSource::AppDatabase,
            user: PhantomData,
        }
    }

    /// Use the writer pool of Laravel's default PostgreSQL connection.
    #[cfg(feature = "database-postgres")]
    pub fn postgres() -> Self {
        Self {
            source: CenterSource::AppPostgres,
            user: PhantomData,
        }
    }

    /// Use a prepared center, including its pool, push service, device key and route prefix.
    pub fn new(center: NotificationCenter) -> Self {
        Self {
            source: CenterSource::Configured(Box::new(center)),
            user: PhantomData,
        }
    }
}

impl<U> Default for Notifications<U> {
    fn default() -> Self {
        Self {
            source: CenterSource::RegisteredPool,
            user: PhantomData,
        }
    }
}

struct InboxApi(axum::Router);

impl<U: Authenticatable + Receives<Inbox>> ServiceProvider for Notifications<U> {
    fn config(&self, config: &mut Config, _env: &Env) {
        config.set(match &self.source {
            CenterSource::Configured(center) => center.config.clone(),
            _ => CenterConfig::default(),
        });
    }

    fn register(&self, app: &mut Registrar) {
        app.commands().discover(env!("CARGO_CRATE_NAME"));
        let source = self.source.clone();
        app.singleton(move |app| {
            let source = source.clone();
            async move {
                let mut center = match source {
                    CenterSource::Configured(center) => *center,
                    CenterSource::RegisteredPool => {
                        NotificationCenter::new((*app.resolve::<SqlitePool>().await?).clone())
                    }
                    #[cfg(feature = "database-sqlite")]
                    CenterSource::AppDatabase => NotificationCenter::new(
                        laravel::db::default_connection_for::<sqlx::Sqlite>()?
                            .native_pool()
                            .await?,
                    ),
                    #[cfg(feature = "database-postgres")]
                    CenterSource::AppPostgres => NotificationCenter::new(
                        laravel::db::default_connection_for::<sqlx::Postgres>()?
                            .native_pool()
                            .await?,
                    ),
                };
                center.config = app.config().section::<CenterConfig>().clone();
                Ok(center.with_broadcaster(broadcast))
            }
        });
        app.singleton(async |app| {
            let center = app.resolve::<NotificationCenter>().await?;
            Ok(InboxApi(crate::router((*center).clone())))
        });

        let prefix = app
            .config()
            .section::<CenterConfig>()
            .prefix
            .trim_end_matches('/')
            .to_owned();
        let worker = format!("{prefix}/push/worker.js");
        app.routing().routes(move |routes| {
            routes.get(&worker, public_worker);
        });
        app.routing().web(move |routes| {
            routes.prefix(&prefix).group(|routes| {
                routes.any("/", authenticated_api::<U>);
                routes.any("/{*path}", authenticated_api::<U>);
            });
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        app.resolve::<NotificationCenter>().await?.migrate().await?;
        Ok(())
    }
}

/// Restore snoozed notifications that are due and broadcast their committed changes.
#[command("inertia-notifications:unsnooze")]
async fn unsnooze(
    center: Inject<NotificationCenter>,
    console: &mut Console,
) -> laravel::Result<()> {
    let restored = center
        .unsnooze_due(laravel::now().timestamp().as_second())
        .await?;
    console.line(format!("Restored {restored} snoozed notifications."));
    Ok(())
}

async fn authenticated_api<U: Authenticatable + Receives<Inbox>>(
    user: Authenticated<U>,
    api: Inject<InboxApi>,
    request: AxumRequest,
) -> laravel::Result<Response> {
    let recipient = user.route().ok_or_else(|| laravel::abort(403))?;
    Ok(forward(&api, request, Some(recipient.0)).await)
}

async fn public_worker(api: Inject<InboxApi>, request: AxumRequest) -> Response {
    forward(&api, request, None).await
}

async fn forward(
    api: &InboxApi,
    mut request: AxumRequest,
    recipient: Option<Recipient>,
) -> Response {
    // Axum accumulates path parameters in request extensions. The outer Laravel wildcard
    // would otherwise become an extra parameter in endpoints that extract a single ID.
    request.extensions_mut().clear();
    if let Some(recipient) = recipient {
        request.extensions_mut().insert(recipient);
    }
    let Ok(response) = api.0.clone().oneshot(request).await;
    Response::from_http(response)
}

/// Add this prop under `crate::SHARED_PROP` in the application's existing
/// Inertia middleware. Counts load when the page renders, including on partial reloads.
pub async fn shared_inbox<U: Authenticatable + Receives<Inbox>>(
    request: &Request,
) -> laravel::Result<Prop> {
    let Some(route) = request.user::<U>().await?.and_then(|user| user.route()) else {
        return Ok(inertia::always(serde_json::Value::Null));
    };
    let cookie = NotificationCenter::device_cookie(request.headers()).map(str::to_owned);
    Ok(inertia::try_lazy(move || async move {
        let center = laravel::resolve::<NotificationCenter>().await?;
        Ok::<_, laravel::Error>(center.shared_prop(&route.0, cookie.as_deref()).await?)
    })
    .always())
}

/// Install notifications on web routes. The wrapped Inertia middleware keeps its root view,
/// shared props, asset version, page configuration, and error component.
pub fn middleware<U: Authenticatable + Receives<Inbox>>(
    app: impl inertia::Middleware,
) -> impl IntoMiddleware {
    inertia_with_toasts::<U>(ShareInbox(app, PhantomData::<fn() -> U>))
}

struct ShareInbox<M, U>(M, PhantomData<fn() -> U>);

impl<M: inertia::Middleware, U: Authenticatable + Receives<Inbox>> inertia::Middleware
    for ShareInbox<M, U>
{
    async fn share(&self, request: &Request) -> laravel::Result<inertia::Props> {
        let mut props = self.0.share(request).await?;
        if !props.contains_key(crate::SHARED_PROP) {
            props.insert(crate::SHARED_PROP, shared_inbox::<U>(request).await?);
        }
        Ok(props)
    }

    fn version(&self) -> Option<String> {
        self.0.version()
    }
    fn configure(&self, config: inertia::Config) -> inertia::Config {
        self.0.configure(config)
    }
    fn root_view(&self, page: &inertia::RootPage<'_>) -> laravel::Result<laravel::view::Html> {
        self.0.root_view(page)
    }
    fn error_page(&self) -> Option<&str> {
        self.0.error_page()
    }
}

/// Install in the web group in place of `inertia::middleware(middleware)`. Handlers can
/// call [`Toast::flash`] without extracting a queue. The two layers share Laravel's session with Inertia.
pub fn inertia_with_toasts<U: Authenticatable + Receives<Inbox>>(
    middleware: impl inertia::Middleware,
) -> impl IntoMiddleware {
    let toasts = Arc::new(ToastMiddleware::new(
        |session: Session| async move { session.get::<Value>(SESSION_FLASH_KEY) },
        |session: Session, value: Option<Value>| async move {
            match value {
                Some(flash) => session.put(SESSION_FLASH_KEY, flash),
                None => session.forget(SESSION_FLASH_KEY),
            }
        },
    ));
    let outer = toasts.clone();
    let capture = axum::middleware::from_fn(
        move |mut request: AxumRequest, next: axum::middleware::Next| {
            if request.extensions().get::<ToastConfig>().is_none()
                && let Some(config) = request
                    .extensions()
                    .get::<Arc<Config>>()
                    .cloned()
                    // Since laravel-rust 0.1.5, the application's config may be in the request's
                    // context instead of its extensions.
                    .or_else(|| laravel::context::Context::current().map(|_| laravel::config()))
                    .and_then(|app| app.get::<ToastConfig>().cloned())
            {
                request.extensions_mut().insert(config);
            }
            let outer = outer.clone();
            async move {
                outer
                    .handle(request, |r| {
                        let flashed = r.extensions().get::<FlashedToasts>().cloned();
                        toast::in_request(flashed, next.run(r))
                    })
                    .await
            }
        },
    );
    let prepare = axum::middleware::from_fn(
        move |auth: Auth<U>, request: AxumRequest, next: axum::middleware::Next| {
            let inner = toasts.clone();
            let flashed = request.extensions().get::<FlashedToasts>().cloned();
            async move {
                // Look up the current user at send time. A handler can log out or switch
                // accounts after entering this middleware.
                let current = Box::new(move || -> RequestInbox {
                    let auth = auth.clone();
                    let flashed = flashed.clone();
                    Box::pin(async move {
                        let mut extensions = axum::http::Extensions::new();
                        if let Some(toasts) = flashed
                            && let Some(route) = auth.user().await?.and_then(|user| user.route())
                        {
                            extensions.insert(toasts);
                            extensions.insert(route.0);
                        }
                        Ok(extensions)
                    })
                });
                REQUEST_INBOX
                    .scope(
                        current,
                        inner.prepare_page(request, |r| next.run(r), ::inertia::axum::is_render),
                    )
                    .await
            }
        },
    );
    (
        layer(capture),
        inertia::middleware(middleware),
        layer(prepare),
    )
}

#[derive(serde::Deserialize, laravel::validation::Validate)]
struct ChannelRequest {
    channel_name: String,
}

/// Use as the handler of the application's private inbox channel pattern in `routing.channels`.
pub async fn authorize_inbox<U: Authenticatable + Receives<Inbox>>(
    user: Authenticated<U>,
    request: Request,
) -> bool {
    user.route().is_some_and(|route| {
        request.parse::<ChannelRequest>().is_ok_and(|input| {
            input.channel_name.strip_prefix("private-") == Some(route.0.channel().as_str())
        })
    })
}

/// Connect a customized center to Laravel's broadcast connection. The center emits committed
/// changes synchronously. Laravel's background task retains the application context and reports
/// any error queuing the broadcast through its exception handler.
pub fn broadcast(event: Broadcast) {
    let result = laravel::task::background(async move {
        let send = laravel::broadcast::private(event.channel).send(event.event, event.payload);
        match event.except_socket {
            Some(socket) => send.except_socket(socket).await,
            None => send.await,
        }
    });
    if let Err(error) = result {
        laravel::report(error);
    }
}
