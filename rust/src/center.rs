use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use indexmap::IndexMap;
use jiff::Timestamp;
use ring::{digest, hmac};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use url::Url;

use crate::{
    digest::DigestQueue,
    inbox::{InboxCounts, InboxScope},
    preferences::{PreferenceConfig, PreferenceError, PreferenceStore, StoredPreferences},
    push::{PushConfig, PushError, PushService},
    store::InboxStore,
};

/// The default URL path prefix of the inbox routes.
pub const DEFAULT_PREFIX: &str = "/_inertia-notifications";
/// The key of the Inertia shared prop that holds the inbox summary.
pub const SHARED_PROP: &str = "inertiauiInbox";
/// The private broadcast channel of published announcements, used while
/// `broadcast_announcements` is enabled.
pub const ANNOUNCEMENTS_CHANNEL: &str = "inertiaui.announcements";

/// The application supplies this extension from its authenticated session.
/// Context, audience membership and preference categories must be resolved on the server.
#[derive(Clone)]
pub struct Recipient {
    /// The recipient's morph type, such as `user` or `App\Models\User`.
    pub kind: String,
    /// The recipient's key, as a string.
    pub id: String,
    /// The key of the current team or tenant, or `None` outside a team context.
    pub context: Option<String>,
    /// The announcement audiences the recipient belongs to.
    pub audiences: Vec<String>,
    /// The category keys shown in preferences. `None` shows every configured category;
    /// an empty list shows none. This does not change notification delivery.
    pub preference_categories: Option<Vec<String>>,
    /// The private broadcast channel. `None` uses the kind, with dots for backslashes,
    /// and the ID, such as `App.Models.User.1`.
    pub broadcast_channel: Option<String>,
    /// The recipient's locale, such as `en` or `pt_BR`, which sets the language of their pushes.
    pub locale: Option<String>,
    /// Translates a key or text into the recipient's language. The default returns it unchanged.
    pub translate: Arc<dyn Fn(&str) -> String + Send + Sync>,
}

impl std::fmt::Debug for Recipient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recipient")
            .field("kind", &self.kind)
            .field("id", &self.id)
            .field("context", &self.context)
            .field("audiences", &self.audiences)
            .field("preference_categories", &self.preference_categories)
            .field("broadcast_channel", &self.broadcast_channel)
            .field("locale", &self.locale)
            .finish_non_exhaustive()
    }
}

impl Recipient {
    /// Create a recipient without a context, audiences or locale, whose translator returns text unchanged.
    pub fn new(kind: impl Into<String>, id: impl ToString) -> Self {
        Self {
            kind: kind.into(),
            id: id.to_string(),
            context: None,
            audiences: Vec::new(),
            preference_categories: None,
            broadcast_channel: None,
            locale: None,
            translate: Arc::new(str::to_owned),
        }
    }

    /// Return the owner key of the recipient's notifications, the JSON array `[kind, id]`.
    pub fn owner(&self) -> String {
        json!([self.kind, self.id]).to_string()
    }

    /// Return the name of the recipient's private broadcast channel, such as `App.Models.User.1`.
    pub fn channel(&self) -> String {
        self.broadcast_channel
            .clone()
            .unwrap_or_else(|| format!("{}.{}", self.kind.replace('\\', "."), self.id))
    }

    pub(crate) fn shows_preference_category(&self, key: &str) -> bool {
        self.preference_categories
            .as_ref()
            .is_none_or(|categories| categories.iter().any(|category| category == key))
    }

    fn identity(&self) -> String {
        let bytes =
            serde_json::to_vec(&(&self.kind, &self.id, &self.context)).expect("strings serialize");
        URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, &bytes).as_ref())
    }
}

/// A custom inbox tab that lists the notifications of a category or with given data.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InboxTab {
    /// The tab's label, translated for the recipient.
    pub label: String,
    /// The category the tab lists, or `None` for every category.
    pub category: Option<String>,
    /// The extra data values a notification must match to show in the tab. Values must be
    /// strings, numbers or booleans.
    #[serde(default)]
    pub data: Map<String, Value>,
}

/// The most toasts, real-time arrivals and pushes a recipient receives for a category.
#[derive(Clone, Debug)]
pub struct Throttle {
    /// The most notifications that alert the recipient within the window.
    pub limit: u32,
    /// The length of the window, in seconds.
    pub seconds: u32,
}

/// The notification center's settings: routes, inbox actions, tabs, preferences, throttling and broadcasts.
#[derive(Clone, Debug)]
pub struct CenterConfig {
    /// The URL path of the inbox routes. Defaults to [`DEFAULT_PREFIX`].
    pub prefix: String,
    /// Canonical public application URL for push links and cross-origin Inertia redirects.
    pub origin: Url,
    /// Notifications per page in the panel and on the inbox page, from 1 to 100. Defaults to 20.
    pub per_page: u32,
    /// Whether users may select notifications to change them together. Defaults to `true`.
    pub selectable: bool,
    /// What users may do besides reading: `snooze`, `archive`, `mute` and `delete`.
    /// Defaults to all but `delete`.
    pub actions: Vec<String>,
    /// Custom tabs by key, shown after the built-in tabs.
    pub tabs: IndexMap<String, InboxTab>,
    /// The category keys and labels of the filter buttons below the tabs, in display order.
    pub category_filter: IndexMap<String, String>,
    /// The preference categories, channels and options.
    pub preferences: PreferenceConfig,
    /// Throttles by category key.
    pub throttle: IndexMap<String, Throttle>,
    /// Broadcast new notifications to the recipient's open pages. Defaults to `false`.
    pub broadcast_notifications: bool,
    /// Broadcast inbox changes to the recipient's other sessions. Defaults to `false`.
    pub broadcast_changes: bool,
    /// Broadcast published announcements on [`ANNOUNCEMENTS_CHANNEL`]. Defaults to `false`.
    pub broadcast_announcements: bool,
    /// The database connection of the notification tables, such as the central database of a
    /// multi-tenant application whose default connection is the current tenant's. `None`, the
    /// default, keeps the tables on the default connection.
    ///
    /// The crate reads this option from the application's `CenterConfig` section whenever it
    /// queries its tables, so the stores, the migrations and the console commands use the
    /// connection, even inside [`db::using_connection`](laravel::db::using_connection). The
    /// [`Notifications`](crate::Notifications) provider sets the section from its center. An
    /// application that uses a center without the provider sets the section itself, and
    /// [`NotificationCenter::validate`] fails when the center's connection differs from it.
    pub connection: Option<String>,
}

impl Default for CenterConfig {
    fn default() -> Self {
        Self {
            prefix: DEFAULT_PREFIX.into(),
            origin: Url::parse("http://localhost").expect("valid URL"),
            per_page: 20,
            selectable: true,
            actions: ["snooze", "archive", "mute"].map(String::from).to_vec(),
            tabs: IndexMap::new(),
            category_filter: IndexMap::new(),
            preferences: PreferenceConfig::default(),
            throttle: IndexMap::new(),
            broadcast_notifications: false,
            broadcast_changes: false,
            broadcast_announcements: false,
            connection: None,
        }
    }
}

impl CenterConfig {
    /// Return the prefix without a trailing slash.
    pub fn route_prefix(&self) -> &str {
        self.prefix.trim_end_matches('/')
    }

    /// Return whether `actions` lists the given action, such as `archive`.
    pub fn offers(&self, action: &str) -> bool {
        self.actions.iter().any(|allowed| allowed == action)
    }

    fn validate(&self) -> Result<(), CenterError> {
        self.preferences.validate()?;
        if !self.prefix.starts_with('/')
            || self.prefix.starts_with("//")
            || self
                .prefix
                .chars()
                .any(|c| matches!(c, '{' | '}' | '?' | '#' | '\\') || c.is_whitespace())
        {
            return Err(CenterError::Invalid(
                "prefix must be a static, absolute URL path".into(),
            ));
        }
        if !(1..=100).contains(&self.per_page) {
            return Err(CenterError::Invalid(
                "per_page must be between 1 and 100".into(),
            ));
        }
        if !matches!(self.origin.scheme(), "http" | "https") || !self.origin.has_host() {
            return Err(CenterError::Invalid("origin must be an HTTP(S) URL".into()));
        }
        for (name, tab) in &self.tabs {
            if name.is_empty()
                || matches!(name.as_str(), "all" | "unread" | "archived" | "snoozed")
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            {
                return Err(CenterError::Invalid(format!(
                    "Invalid inbox tab name {name}"
                )));
            }
            if tab.data.iter().any(|(key, value)| {
                key.is_empty()
                    || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    || !(value.is_string() || value.is_boolean() || value.is_number())
            }) {
                return Err(CenterError::Invalid(format!(
                    "Invalid data filter for tab {name}"
                )));
            }
        }
        Ok(())
    }
}

/// A committed change ready for the application's private broadcast transport.
#[derive(Debug, Clone)]
pub struct Broadcast {
    /// The private channel to broadcast on, such as `App.Models.User.1`.
    pub channel: String,
    /// The event name, such as `inertiaui.inbox.changed`.
    pub event: &'static str,
    /// The event's JSON data.
    pub payload: Value,
    /// The socket ID of the session that made the change, which does not receive the event.
    pub except_socket: Option<String>,
}

/// An error from the notification center.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CenterError {
    /// A database query failed.
    #[error("{0}")]
    Database(laravel::Error),
    /// A preference update failed validation, or preferences could not be stored or applied.
    #[error(transparent)]
    Preferences(#[from] PreferenceError),
    /// A Web Push operation failed.
    #[error(transparent)]
    Push(#[from] PushError),
    /// The configuration or input is invalid, with a message that says why.
    #[error("{0}")]
    Invalid(String),
}

impl From<laravel::Error> for CenterError {
    fn from(error: laravel::Error) -> Self {
        Self::Database(error)
    }
}

/// The inbox, preferences, digests and optional Web Push of an application, on its default
/// database connection or the one that [`CenterConfig::connection`] names.
#[derive(Clone)]
pub struct NotificationCenter {
    /// The store of notifications, announcements and their read state.
    pub inbox: InboxStore,
    /// The recipients' notification preferences.
    pub preferences: PreferenceStore,
    /// The queue of notifications held for digests.
    pub digests: DigestQueue,
    /// The Web Push service, or `None` until [`with_push`](Self::with_push) enables push.
    pub push: Option<PushService>,
    /// The center's settings.
    pub config: CenterConfig,
    device_key: Option<hmac::Key>,
    broadcaster: Option<Arc<dyn Fn(Broadcast) + Send + Sync>>,
}

impl std::fmt::Debug for NotificationCenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotificationCenter")
            .field("inbox", &self.inbox)
            .field("preferences", &self.preferences)
            .field("digests", &self.digests)
            .field("push", &self.push)
            .field("config", &self.config)
            .field(
                "device_key",
                &self.device_key.as_ref().map(|_| crate::Redacted),
            )
            .field("broadcaster", &self.broadcaster.is_some())
            .finish()
    }
}

impl Default for NotificationCenter {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationCenter {
    /// Create a center with the default configuration and without push. Its tables live on the
    /// application's default database connection, or on the one that
    /// [`CenterConfig::connection`] names, and the [`migrations`](crate::migrations) create them.
    pub fn new() -> Self {
        Self {
            inbox: InboxStore::new(),
            preferences: PreferenceStore::new(),
            digests: DigestQueue::new(),
            push: None,
            config: CenterConfig::default(),
            device_key: None,
            broadcaster: None,
        }
    }

    /// Pass each committed change to this callback, such as the application's broadcast connection.
    #[must_use]
    pub fn with_broadcaster(
        mut self,
        callback: impl Fn(Broadcast) + Send + Sync + 'static,
    ) -> Self {
        self.broadcaster = Some(Arc::new(callback));
        self
    }

    /// Supply the same secret on each application instance to authenticate device cookies.
    pub fn with_push(
        mut self,
        config: PushConfig,
        cookie_secret: &[u8; 32],
    ) -> Result<Self, CenterError> {
        self.push = Some(PushService::new(config)?);
        self.device_key = Some(hmac::Key::new(hmac::HMAC_SHA256, cookie_secret));
        self.config.preferences.push_enabled = true;
        Ok(self)
    }

    /// Check the configuration: the route prefix, the actions, the tabs and the preferences. Inside
    /// an application, also check that the center's `connection` is the application's, which the
    /// stores, the migrations and the console commands read.
    pub fn validate(&self) -> Result<(), CenterError> {
        self.config.validate()?;
        if laravel::context::Context::current().is_some()
            && crate::connection_name() != self.config.connection
        {
            return Err(CenterError::Invalid(
                "connection must be the one of the application's CenterConfig section, which the \
                 Notifications provider sets from its center"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Send a new notification. For a retried job, generate a UUID once when enqueuing
    /// the job and pass that UUID to `deliver` each time the worker runs.
    pub async fn notify(
        &self,
        user: &Recipient,
        kind: &str,
        message: &crate::InboxMessage,
    ) -> Result<Option<Value>, CenterError> {
        self.deliver(user, &uuid::Uuid::new_v4().to_string(), kind, message)
            .await
    }

    /// Pass a broadcast to the broadcaster. Without a broadcaster, do nothing.
    pub fn emit(
        &self,
        channel: String,
        event: &'static str,
        payload: Value,
        except_socket: Option<String>,
    ) {
        if let Some(broadcast) = &self.broadcaster {
            broadcast(Broadcast {
                channel,
                event,
                payload,
                except_socket,
            });
        }
    }

    pub(crate) fn scope_with(
        &self,
        recipient: &Recipient,
        prefs: &StoredPreferences,
    ) -> InboxScope {
        let mut scope = InboxScope::new(recipient.owner());
        scope.context.clone_from(&recipient.context);
        scope.translate = recipient.translate.clone();
        scope.audiences.clone_from(&recipient.audiences);
        scope.mute_enabled = self.config.offers("mute");
        let cfg = &self.config.preferences;
        let now = Timestamp::now();
        for key in cfg.categories.keys() {
            if !prefs.allows(cfg, Some(key), "inbox") {
                scope.disabled_categories.push(key.clone());
            }
            if prefs.silences(cfg, Some(key), now) {
                scope.quiet_categories.push(key.clone());
            }
        }
        scope
    }

    /// Return the inbox scope of the recipient's context, audiences and category preferences.
    pub async fn scope(&self, recipient: &Recipient) -> Result<InboxScope, CenterError> {
        let prefs = self.preferences.get(&recipient.owner()).await?;
        Ok(self.scope_with(recipient, &prefs))
    }

    /// Read inbox counts for this recipient's context, audiences, and preferences.
    pub async fn counts_for(&self, recipient: &Recipient) -> Result<InboxCounts, CenterError> {
        let scope = self.scope(recipient).await?;
        Ok(self.inbox.counts(&scope).await?)
    }

    /// The string passed here is the signed device cookie's value, as received from the browser.
    pub async fn shared_prop(
        &self,
        recipient: &Recipient,
        device_cookie: Option<&str>,
    ) -> Result<Value, CenterError> {
        self.shared_prop_at(recipient, device_cookie, self.config.route_prefix())
            .await
    }

    /// Share a server-generated inbox URL for a concrete route mounted with `router_at`.
    pub async fn shared_prop_at(
        &self,
        recipient: &Recipient,
        device_cookie: Option<&str>,
        path: &str,
    ) -> Result<Value, CenterError> {
        let prefs = self.preferences.get(&recipient.owner()).await?;
        let scope = self.scope_with(recipient, &prefs);
        let mut summary = self.inbox.summary(&scope).await?;
        let cfg = &self.config;
        let push = match &self.push {
            Some(service) => {
                service
                    .shared_prop(
                        &scope.owner,
                        self.device_hash(device_cookie),
                        &format!("{}/push/worker.js", cfg.route_prefix()),
                    )
                    .await?
            }
            None => Value::Null,
        };
        // A concurrent pause must not be sent with a newer revision than the pause itself.
        let pause = if cfg.preferences.pause_enabled {
            let latest = self.preferences.get(&scope.owner).await?;
            Some(json!({
                "until": latest.paused_until(&cfg.preferences, Timestamp::now()),
                "presets": cfg.preferences.pause_presets(),
            }))
        } else {
            None
        };
        let actions: Vec<_> = ["snooze", "archive", "mute", "delete"]
            .into_iter()
            .filter(|action| cfg.offers(action))
            .collect();
        let categories: IndexMap<_, _> = cfg
            .category_filter
            .iter()
            .map(|(key, label)| (key, (recipient.translate)(label)))
            .collect();
        let tabs: IndexMap<_, _> = cfg
            .tabs
            .iter()
            .map(|(key, tab)| {
                (
                    key,
                    InboxTab {
                        label: (recipient.translate)(&tab.label),
                        ..tab.clone()
                    },
                )
            })
            .collect();
        // The clients concatenate "/counts" and similar suffixes with this URL.
        // At the site root an origin keeps both those links and the index URL valid.
        let mount = path.trim_end_matches('/');
        let url = if mount.is_empty() {
            cfg.origin.origin().ascii_serialization()
        } else {
            mount.to_owned()
        };
        let fields = json!({
            "url": url, "channel": recipient.channel(), "user": recipient.identity(),
            "announcementsChannel": cfg.broadcast_announcements.then_some(ANNOUNCEMENTS_CHANNEL),
            "allowedActions": actions, "selectable": cfg.selectable,
            "tabs": tabs, "categoryFilter": categories, "pause": pause, "push": push,
        });
        summary
            .as_object_mut()
            .expect("inbox summary is an object")
            .extend(fields.as_object().unwrap().clone());
        Ok(summary)
    }

    pub(crate) fn sign_device(&self, hash: &str) -> Option<String> {
        let signature = hmac::sign(self.device_key.as_ref()?, hash.as_bytes());
        Some(format!(
            "{hash}.{}",
            URL_SAFE_NO_PAD.encode(signature.as_ref())
        ))
    }

    /// Return the device hash of a signed device cookie value, or `None` when the signature
    /// does not verify or push is not enabled.
    pub fn device_hash<'a>(&self, cookie: Option<&'a str>) -> Option<&'a str> {
        let (hash, signature) = cookie?.split_once('.')?;
        let bytes = URL_SAFE_NO_PAD.decode(signature).ok()?;
        hmac::verify(self.device_key.as_ref()?, hash.as_bytes(), &bytes).ok()?;
        Some(hash)
    }
}
