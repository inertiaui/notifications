use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use indexmap::IndexMap;
use jiff::Timestamp;
use ring::{digest, hmac};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::SqlitePool;
use url::Url;

use crate::{
    digest::DigestQueue,
    inbox::{InboxCounts, InboxScope},
    preferences::{PreferenceConfig, PreferenceError, PreferenceStore, StoredPreferences},
    push::{PushConfig, PushError, PushService},
    store::InboxStore,
};

pub const DEFAULT_PREFIX: &str = "/_inertia-notifications";
pub const SHARED_PROP: &str = "inertiauiInbox";
pub const ANNOUNCEMENTS_CHANNEL: &str = "inertiaui.announcements";

/// The application supplies this extension from its authenticated session.
/// Context and audience membership must be resolved on the server.
#[derive(Clone)]
pub struct Recipient {
    pub kind: String,
    pub id: String,
    pub context: Option<String>,
    pub audiences: Vec<String>,
    pub broadcast_channel: Option<String>,
    pub locale: Option<String>,
    pub translate: Arc<dyn Fn(&str) -> String + Send + Sync>,
}

impl Recipient {
    pub fn new(kind: impl Into<String>, id: impl ToString) -> Self {
        Self {
            kind: kind.into(),
            id: id.to_string(),
            context: None,
            audiences: Vec::new(),
            broadcast_channel: None,
            locale: None,
            translate: Arc::new(str::to_owned),
        }
    }

    pub fn owner(&self) -> String {
        json!([self.kind, self.id]).to_string()
    }

    pub fn channel(&self) -> String {
        self.broadcast_channel
            .clone()
            .unwrap_or_else(|| format!("{}.{}", self.kind.replace('\\', "."), self.id))
    }

    fn identity(&self) -> String {
        let bytes =
            serde_json::to_vec(&(&self.kind, &self.id, &self.context)).expect("strings serialize");
        URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, &bytes).as_ref())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InboxTab {
    pub label: String,
    pub category: Option<String>,
    #[serde(default)]
    pub data: Map<String, Value>,
}

#[derive(Clone)]
pub struct Throttle {
    pub limit: u32,
    pub seconds: u32,
}

#[derive(Clone)]
pub struct CenterConfig {
    pub prefix: String,
    /// Canonical public application URL for push links and cross-origin Inertia redirects.
    pub origin: Url,
    pub per_page: u32,
    pub selectable: bool,
    pub actions: Vec<String>,
    pub tabs: IndexMap<String, InboxTab>,
    pub category_filter: IndexMap<String, String>,
    pub preferences: PreferenceConfig,
    pub throttle: IndexMap<String, Throttle>,
    pub broadcast_notifications: bool,
    pub broadcast_changes: bool,
    pub broadcast_announcements: bool,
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
        }
    }
}

impl CenterConfig {
    pub fn route_prefix(&self) -> &str {
        self.prefix.trim_end_matches('/')
    }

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
    pub channel: String,
    pub event: &'static str,
    pub payload: Value,
    pub except_socket: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum CenterError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Preferences(#[from] PreferenceError),
    #[error(transparent)]
    Push(#[from] PushError),
    #[error("{0}")]
    Invalid(String),
    #[error("not found")]
    NotFound,
}

#[derive(Clone)]
pub struct NotificationCenter {
    pub inbox: InboxStore,
    pub preferences: PreferenceStore,
    pub digests: DigestQueue,
    pub push: Option<PushService>,
    pub config: CenterConfig,
    device_key: Option<hmac::Key>,
    broadcaster: Option<Arc<dyn Fn(Broadcast) + Send + Sync>>,
}

impl NotificationCenter {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            inbox: InboxStore::new(pool.clone()),
            preferences: PreferenceStore::new(pool.clone()),
            digests: DigestQueue::new(pool),
            push: None,
            config: CenterConfig::default(),
            device_key: None,
            broadcaster: None,
        }
    }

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
        self.push = Some(PushService::new(self.inbox.pool.clone(), config)?);
        self.device_key = Some(hmac::Key::new(hmac::HMAC_SHA256, cookie_secret));
        self.config.preferences.push_enabled = true;
        Ok(self)
    }

    pub async fn migrate(&self) -> Result<(), CenterError> {
        self.config.validate()?;
        self.inbox.migrate().await?;
        self.preferences.migrate().await?;
        if let Some(push) = &self.push {
            push.migrate().await?;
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

    pub fn device_hash<'a>(&self, cookie: Option<&'a str>) -> Option<&'a str> {
        let (hash, signature) = cookie?.split_once('.')?;
        let bytes = URL_SAFE_NO_PAD.decode(signature).ok()?;
        hmac::verify(self.device_key.as_ref()?, hash.as_bytes(), &bytes).ok()?;
        Some(hash)
    }
}
