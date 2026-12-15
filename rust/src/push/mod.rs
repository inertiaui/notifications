//! Browser subscriptions, Declarative Web Push payloads and RFC 8291 delivery.
mod crypto;
mod payload;
mod sender;

use jiff::Timestamp;
use laravel::db::{self, col, values};
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use thiserror::Error;
use url::Url;

pub use crypto::{MAX_PAYLOAD_BYTES, Vapid, encrypt};
pub use payload::PushPayload;
pub use sender::{DeliveryResult, PushFuture, PushRequest, PushResponse, PushTransport};

/// The name of the cookie that holds the current browser's signed device hash.
pub const DEVICE_COOKIE: &str = "inertiaui_push_device";
/// The service worker script, served at `{prefix}/push/worker.js`.
pub const WORKER_SCRIPT: &str = include_str!("worker.js");

/// An error from Web Push setup, subscriptions or delivery.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PushError {
    /// The input is invalid: the field, such as `keys.p256dh`, and the message.
    #[error("{0}: {1}")]
    Validation(&'static str, &'static str),
    /// The VAPID keys or subject are invalid.
    #[error("{0}")]
    Configuration(&'static str),
    /// The payload exceeds [`MAX_PAYLOAD_BYTES`], even after shortening its body and title.
    #[error("The push payload does not fit in one encrypted record")]
    PayloadTooLarge,
    /// Generating a key, signing or encrypting failed.
    #[error("Web push cryptography failed")]
    Crypto,
    /// A database query failed.
    #[error("{0}")]
    Database(laravel::Error),
    /// The HTTPS client for push services could not be built.
    #[error("Could not construct the push HTTP client")]
    HttpClient,
    /// A queued payload or a stored timestamp is invalid.
    #[error("The saved push payload is invalid")]
    Payload,
}

impl From<laravel::Error> for PushError {
    fn from(error: laravel::Error) -> Self {
        Self::Database(error)
    }
}

/// Web Push settings: the VAPID identity, allowed push services, time to live and fallback icon.
#[derive(Clone, Debug)]
pub struct PushConfig {
    /// The VAPID key pair and subject that sign each push.
    pub vapid: Vapid,
    /// The push service hosts that subscriptions may use. A `*.` prefix matches any subdomain.
    /// Defaults to the services of Chrome, Firefox, Safari and Edge.
    pub hosts: Vec<String>,
    /// How long a push service keeps an undelivered push, in seconds. Defaults to 86,400.
    pub ttl: u32,
    /// The absolute URL of the icon of a push whose actor has no avatar URL.
    pub icon: Option<String>,
}

impl PushConfig {
    /// Create a configuration from base64url VAPID keys and a `mailto:` or `https://` subject,
    /// with the default hosts and time to live. Invalid or mismatched keys return
    /// [`PushError::Configuration`].
    pub fn new(public_key: &str, private_key: &str, subject: &str) -> Result<Self, PushError> {
        Ok(Self {
            vapid: Vapid::new(public_key, private_key, subject)?,
            hosts: [
                "fcm.googleapis.com",
                "*.push.services.mozilla.com",
                "*.push.apple.com",
                "*.notify.windows.com",
            ]
            .map(String::from)
            .into(),
            ttl: 86400,
            icon: None,
        })
    }

    fn endpoint(&self, endpoint: &str) -> Result<Url, PushError> {
        let invalid = || {
            PushError::Validation(
                "endpoint",
                "A listed HTTPS push service endpoint is required",
            )
        };
        if endpoint.len() > 2048
            || !endpoint.starts_with("https://")
            || endpoint
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return Err(invalid());
        }
        let url = Url::parse(endpoint).map_err(|_| invalid())?;
        let host = url.host_str().ok_or_else(invalid)?;
        if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
            return Err(invalid());
        }
        let listed = self.hosts.iter().any(|pattern| {
            let pattern = pattern.to_ascii_lowercase();
            match pattern.strip_prefix("*.") {
                Some(domain) => host
                    .strip_suffix(domain)
                    .and_then(|prefix| prefix.strip_suffix('.'))
                    .is_some_and(|subdomains| {
                        subdomains.split('.').all(|label| {
                            !label.is_empty()
                                && label
                                    .bytes()
                                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                        })
                    }),
                None => host.eq_ignore_ascii_case(&pattern),
            }
        });
        if listed { Ok(url) } else { Err(invalid()) }
    }
}

/// The keys that encrypt pushes for one browser subscription.
#[derive(Deserialize)]
pub struct SubscriptionKeys {
    /// The browser's P-256 public key, as a base64url uncompressed point.
    pub p256dh: String,
    /// The browser's 16-byte authentication secret, base64url-encoded.
    pub auth: String,
}

impl std::fmt::Debug for SubscriptionKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SubscriptionKeys")
            .field("p256dh", &self.p256dh)
            .field("auth", &crate::Redacted)
            .finish()
    }
}

/// A browser's push subscription, in the JSON format of `PushSubscription.toJSON()`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscribeRequest {
    /// The push service URL that receives this browser's pushes.
    pub endpoint: String,
    /// When the subscription expires, in milliseconds since the Unix epoch, or `None` if it does not.
    pub expiration_time: Option<i64>,
    /// The keys that encrypt pushes for this browser.
    pub keys: SubscriptionKeys,
    /// Save the subscription only for a device the recipient still has, so a removed device
    /// stays removed. Defaults to `false`.
    #[serde(default)]
    pub refresh: bool,
}

impl std::fmt::Debug for SubscribeRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SubscribeRequest")
            .field("endpoint", &crate::Redacted)
            .field("expiration_time", &self.expiration_time)
            .field("keys", &self.keys)
            .field("refresh", &self.refresh)
            .finish()
    }
}

impl SubscribeRequest {
    fn validate(&self, config: &PushConfig) -> Result<(Vec<u8>, Vec<u8>), PushError> {
        config.endpoint(&self.endpoint)?;
        if self
            .expiration_time
            .is_some_and(|ms| !(0..=253402214399999).contains(&ms))
        {
            return Err(PushError::Validation(
                "expirationTime",
                "The expiration must be an in-range Unix timestamp in milliseconds",
            ));
        }
        let public = crypto::decode(&self.keys.p256dh).ok_or(PushError::Validation(
            "keys.p256dh",
            "Invalid P-256 public key",
        ))?;
        crypto::validate_public_key(&public)?;
        let auth = crypto::decode(&self.keys.auth)
            .filter(|bytes| bytes.len() == 16)
            .ok_or(PushError::Validation(
                "keys.auth",
                "The authentication secret must contain 16 bytes",
            ))?;
        Ok((public, auth))
    }
}

/// A recipient's subscribed browser, as listed in their notification preferences.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// The device ID, which [`PushService::remove_device`] accepts.
    pub id: i64,
    /// The browser name from the user agent, such as `Firefox`, or `None` when unknown.
    pub browser: Option<&'static str>,
    /// The operating system from the user agent, such as `macOS`, or `None` when unknown.
    pub platform: Option<&'static str>,
    /// When the browser last saved its subscription, as an RFC 3339 timestamp.
    pub active_at: String,
    /// Whether this is the browser of the current request.
    pub current: bool,
}

/// Stores browser subscriptions and queues, encrypts and sends pushes to their push services.
/// The devices and queued pushes live on the application's default database connection, or on
/// the one that [`CenterConfig::connection`](crate::CenterConfig::connection) names.
#[derive(Clone)]
pub struct PushService {
    config: Arc<PushConfig>,
    transport: Arc<dyn PushTransport>,
}

impl std::fmt::Debug for PushService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PushService")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

fn fingerprint(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hash = String::with_capacity(64);
    for byte in digest(&SHA256, bytes).as_ref() {
        write!(hash, "{byte:02x}").expect("writing to a String is infallible");
    }
    hash
}

/// A browser's subscription, as the device list reads it.
#[derive(db::FromRow)]
struct DeviceRow {
    id: i64,
    endpoint_hash: String,
    user_agent: Option<String>,
    updated_at: i64,
}

/// The counts that `diagnostics` reports.
#[derive(db::FromRow)]
struct Diagnostics {
    total: i64,
    rotated: i64,
    expired: i64,
}

impl PushService {
    /// Create a service that sends over HTTPS. Returns [`PushError::HttpClient`] when the
    /// client cannot be built.
    pub fn new(config: PushConfig) -> Result<Self, PushError> {
        Ok(Self::with_transport(
            config,
            Arc::new(sender::HttpTransport::new()?),
        ))
    }

    /// Create a service that sends through the given transport, such as a test double.
    pub fn with_transport(config: PushConfig, transport: Arc<dyn PushTransport>) -> Self {
        Self {
            config: Arc::new(config),
            transport,
        }
    }

    /// Return the push configuration.
    pub fn config(&self) -> &PushConfig {
        &self.config
    }

    /// Counts all devices, devices requiring renewal, expired devices and pending jobs.
    pub async fn diagnostics(&self) -> Result<(i64, i64, i64, i64), PushError> {
        let key = self.config.vapid.public_key();
        let now = Timestamp::now().as_millisecond();
        let devices = crate::table("inertiaui_push_devices")
            .select([col("*").count().alias("total")])
            .add_select([
                db::raw!("coalesce(sum(case when vapid_key <> {key} then 1 else 0 end), 0)")
                    .alias("rotated"),
                db::raw!("coalesce(sum(case when expires_at < {now} then 1 else 0 end), 0)")
                    .alias("expired"),
            ])
            .first::<Diagnostics>()
            .await?
            .ok_or_else(|| laravel::Error::msg("a count returns a row"))?;
        let queued = crate::table("inertiaui_push_jobs")
            .filter(!col("payload").is_null())
            .count()
            .await?;
        Ok((
            devices.total,
            devices.rotated,
            devices.expired,
            i64::try_from(queued).map_err(laravel::Error::from)?,
        ))
    }

    /// The caller stores the returned hash in a trusted, HTTP-only session or cookie.
    /// A refresh with no matching device clears it, so removed browsers stay removed.
    pub async fn subscribe(
        &self,
        owner: &str,
        current_hash: Option<&str>,
        request: SubscribeRequest,
        agent: Option<&str>,
    ) -> Result<Option<String>, PushError> {
        let (public, auth) = request.validate(&self.config)?;
        let hash = fingerprint(request.endpoint.as_bytes());
        let agent = agent.map(|value| value.chars().take(1000).collect::<String>());
        let now = Timestamp::now().as_millisecond();
        let devices = || crate::table("inertiaui_push_devices").filter(col("owner").eq(owner));
        crate::write(async || {
            if request.refresh
                && !devices()
                    .filter(col("endpoint_hash").eq(current_hash))
                    .exists()
                    .await?
            {
                return Ok(None);
            }
            crate::table("inertiaui_push_devices")
                .upsert(
                    values! {
                        owner: owner,
                        endpoint_hash: hash.as_str(),
                        endpoint: request.endpoint.as_str(),
                        p256dh: public.as_slice(),
                        auth: auth.as_slice(),
                        expires_at: request.expiration_time,
                        user_agent: agent.as_deref(),
                        vapid_key: self.config.vapid.public_key(),
                        updated_at: now,
                    },
                    ["endpoint_hash"],
                    values! {
                        owner: db::excluded("owner"),
                        endpoint: db::excluded("endpoint"),
                        p256dh: db::excluded("p256dh"),
                        auth: db::excluded("auth"),
                        expires_at: db::excluded("expires_at"),
                        user_agent: db::excluded("user_agent"),
                        vapid_key: db::excluded("vapid_key"),
                        updated_at: db::excluded("updated_at"),
                        revision: col("inertiaui_push_devices.revision") + 1,
                    },
                )
                .await?;
            let id: i64 = crate::table("inertiaui_push_devices")
                .filter(col("endpoint_hash").eq(hash.as_str()))
                .value("id")
                .await?
                .ok_or_else(|| laravel::Error::msg("the saved device disappeared"))?;
            if let Some(previous) = current_hash.filter(|previous| *previous != hash) {
                devices()
                    .filter(col("endpoint_hash").eq(previous))
                    .delete()
                    .await?;
            }
            // Keep the 20 most recently active devices of the owner.
            let older: Vec<i64> = devices()
                .filter(col("id").ne(id))
                .order_by(col("updated_at").desc())
                .order_by(col("id").desc())
                .pluck::<i64>("id")
                .await?
                .into_iter()
                .skip(19)
                .collect();
            if !older.is_empty() {
                devices().filter(col("id").is_in(&older)).delete().await?;
            }
            Ok(Some(hash.clone()))
        })
        .await
    }

    /// Return whether `current_hash` names one of the owner's devices. `None` returns `false`.
    pub async fn subscribed(
        &self,
        owner: &str,
        current_hash: Option<&str>,
    ) -> Result<bool, PushError> {
        let Some(hash) = current_hash else {
            return Ok(false);
        };
        Ok(crate::table("inertiaui_push_devices")
            .filter(col("owner").eq(owner) & col("endpoint_hash").eq(hash))
            .exists()
            .await?)
    }

    /// Remove the owner's device with this endpoint. An empty endpoint or one over 2048 bytes
    /// returns [`PushError::Validation`].
    pub async fn unsubscribe(&self, owner: &str, endpoint: &str) -> Result<(), PushError> {
        if endpoint.is_empty() || endpoint.len() > 2048 {
            return Err(PushError::Validation(
                "endpoint",
                "An endpoint of at most 2048 bytes is required",
            ));
        }
        let hash = fingerprint(endpoint.as_bytes());
        crate::write(async || {
            crate::table("inertiaui_push_devices")
                .filter(col("owner").eq(owner) & col("endpoint_hash").eq(hash.as_str()))
                .delete()
                .await
        })
        .await?;
        Ok(())
    }

    /// Remove the owner's device with this ID. An ID of another owner's device does nothing.
    pub async fn remove_device(&self, owner: &str, id: i64) -> Result<(), PushError> {
        crate::write(async || {
            crate::table("inertiaui_push_devices")
                .filter(col("owner").eq(owner) & col("id").eq(id))
                .delete()
                .await
        })
        .await?;
        Ok(())
    }

    /// On login keep the current device only if it belongs to the new user.
    /// Pass None on logout. The result indicates whether to forget the device cookie.
    pub async fn forget_device_on_auth_change(
        &self,
        current_hash: &str,
        signed_in_owner: Option<&str>,
    ) -> Result<bool, PushError> {
        crate::write(async || {
            let device = crate::table("inertiaui_push_devices")
                .filter(col("endpoint_hash").eq(current_hash));
            let owner: Option<String> = device.value("owner").await?;
            let forget = signed_in_owner.is_none() || owner.as_deref() != signed_in_owner;
            if forget {
                device.delete().await?;
            }
            Ok(forget)
        })
        .await
    }

    /// List the owner's devices, most recently active first. The device with `current_hash`
    /// is marked as current.
    pub async fn devices(
        &self,
        owner: &str,
        current_hash: Option<&str>,
    ) -> Result<Vec<Device>, PushError> {
        let rows = crate::table("inertiaui_push_devices")
            .select(["id", "endpoint_hash", "user_agent", "updated_at"])
            .filter(col("owner").eq(owner))
            .order_by(col("updated_at").desc())
            .order_by(col("id").desc())
            .get::<DeviceRow>()
            .await?;
        let mut devices = Vec::with_capacity(rows.len());
        for row in rows {
            let agent = row.user_agent.as_deref().unwrap_or("");
            let browser = agent_label(
                agent,
                &[
                    ("Edg/", "Edge"),
                    ("OPR/", "Opera"),
                    ("Firefox/", "Firefox"),
                    ("FxiOS/", "Firefox"),
                    ("Chrome/", "Chrome"),
                    ("CriOS/", "Chrome"),
                    ("Safari/", "Safari"),
                ],
            );
            let platform = agent_label(
                agent,
                &[
                    ("iPhone", "iOS"),
                    ("iPad", "iPadOS"),
                    ("Android", "Android"),
                    ("Windows", "Windows"),
                    ("Mac OS X", "macOS"),
                    ("Macintosh", "macOS"),
                    ("CrOS", "ChromeOS"),
                    ("Linux", "Linux"),
                ],
            );
            let active_at = Timestamp::from_millisecond(row.updated_at)
                .map_err(|_| PushError::Payload)?
                .to_string();
            devices.push(Device {
                id: row.id,
                browser,
                platform,
                active_at,
                current: Some(row.endpoint_hash.as_str()) == current_hash,
            });
        }
        Ok(devices)
    }

    /// Return the `push` key of the shared prop: the VAPID public key, the worker URL with its
    /// version, and whether the current browser is subscribed.
    pub async fn shared_prop(
        &self,
        owner: &str,
        current_hash: Option<&str>,
        worker_path: &str,
    ) -> Result<Value, PushError> {
        let version = fingerprint(WORKER_SCRIPT.as_bytes());
        Ok(
            json!({"publicKey":self.config.vapid.public_key(),"worker":format!("{worker_path}?v={}",&version[..16]),
             "subscribed":self.subscribed(owner,current_hash).await?}),
        )
    }
}

fn agent_label(agent: &str, names: &[(&str, &'static str)]) -> Option<&'static str> {
    names
        .iter()
        .find(|(needle, _)| agent.contains(needle))
        .map(|(_, name)| *name)
}

#[cfg(test)]
mod tests;
