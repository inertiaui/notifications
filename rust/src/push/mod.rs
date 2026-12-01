//! Browser subscriptions, Declarative Web Push payloads and RFC 8291 delivery.
mod crypto;
mod payload;
mod sender;

use jiff::Timestamp;
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};
use std::sync::Arc;
use thiserror::Error;
use url::Url;

pub use crypto::{MAX_PAYLOAD_BYTES, Vapid, encrypt};
pub use payload::PushPayload;
pub use sender::{DeliveryResult, PushFuture, PushRequest, PushResponse, PushTransport};

pub const DEVICE_COOKIE: &str = "inertiaui_push_device";
pub const WORKER_SCRIPT: &str = include_str!("../../../resources/push/worker.js");

#[derive(Debug, Error)]
pub enum PushError {
    #[error("{0}: {1}")]
    Validation(&'static str, &'static str),
    #[error("{0}")]
    Configuration(&'static str),
    #[error("The push payload does not fit in one encrypted record")]
    PayloadTooLarge,
    #[error("Web push cryptography failed")]
    Crypto,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error("Could not construct the push HTTP client")]
    HttpClient,
    #[error("The saved push payload is invalid")]
    Payload,
}

#[derive(Clone)]
pub struct PushConfig {
    pub vapid: Vapid,
    pub hosts: Vec<String>,
    pub ttl: u32,
    pub icon: Option<String>,
}

impl PushConfig {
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

#[derive(Deserialize)]
pub struct SubscriptionKeys {
    pub p256dh: String,
    pub auth: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscribeRequest {
    pub endpoint: String,
    pub expiration_time: Option<i64>,
    pub keys: SubscriptionKeys,
    #[serde(default)]
    pub refresh: bool,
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: i64,
    pub browser: Option<&'static str>,
    pub platform: Option<&'static str>,
    pub active_at: String,
    pub current: bool,
}

#[derive(Clone)]
pub struct PushService {
    pool: SqlitePool,
    config: Arc<PushConfig>,
    transport: Arc<dyn PushTransport>,
}

fn fingerprint(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hash = String::with_capacity(64);
    for byte in digest(&SHA256, bytes).as_ref() {
        write!(hash, "{byte:02x}").expect("writing to a String is infallible");
    }
    hash
}

impl PushService {
    pub fn new(pool: SqlitePool, config: PushConfig) -> Result<Self, PushError> {
        Ok(Self::with_transport(
            pool,
            config,
            Arc::new(sender::HttpTransport::new()?),
        ))
    }

    pub fn with_transport(
        pool: SqlitePool,
        config: PushConfig,
        transport: Arc<dyn PushTransport>,
    ) -> Self {
        Self {
            pool,
            config: Arc::new(config),
            transport,
        }
    }

    pub fn config(&self) -> &PushConfig {
        &self.config
    }

    /// Counts all devices, devices requiring renewal, expired devices and pending jobs.
    pub async fn diagnostics(&self) -> Result<(i64, i64, i64, i64), PushError> {
        Ok(sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE vapid_key<>?), count(*) FILTER (WHERE expires_at<?),
             (SELECT count(*) FROM inertiaui_push_jobs WHERE payload IS NOT NULL) FROM inertiaui_push_devices"
        ).bind(self.config.vapid.public_key()).bind(Timestamp::now().as_millisecond()).fetch_one(&self.pool).await?)
    }

    pub async fn migrate(&self) -> Result<(), PushError> {
        let mut tx = self.pool.begin().await?;
        sqlx::raw_sql(include_str!("schema.sql"))
            .execute(&mut *tx)
            .await?;
        // A custom pool may disable foreign keys. Mirror the normal cascade
        // when the inbox is installed, also removing receipts after pruning.
        let inbox_installed: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='iun_delivery_ids')"
        ).fetch_one(&mut *tx).await?;
        if inbox_installed {
            sqlx::query("CREATE TRIGGER IF NOT EXISTS inertiaui_push_cleanup AFTER DELETE ON iun_delivery_ids BEGIN
                DELETE FROM inertiaui_push_jobs WHERE owner=OLD.owner AND delivery_id=OLD.delivery;
                END").execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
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
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if request.refresh {
            let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM inertiaui_push_devices WHERE owner=? AND endpoint_hash=?)")
                .bind(owner).bind(current_hash).fetch_one(&mut *tx).await?;
            if !exists {
                tx.commit().await?;
                return Ok(None);
            }
        }
        let id:i64 = sqlx::query_scalar("INSERT INTO inertiaui_push_devices
            (owner, endpoint_hash, endpoint, p256dh, auth, expires_at, user_agent, vapid_key, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(endpoint_hash) DO UPDATE SET owner=excluded.owner, endpoint=excluded.endpoint,
            p256dh=excluded.p256dh, auth=excluded.auth, expires_at=excluded.expires_at,
            user_agent=excluded.user_agent, vapid_key=excluded.vapid_key, updated_at=excluded.updated_at, revision=revision+1 RETURNING id")
            .bind(owner).bind(&hash).bind(&request.endpoint).bind(public).bind(auth)
            .bind(request.expiration_time).bind(agent).bind(self.config.vapid.public_key()).bind(now).fetch_one(&mut *tx).await?;
        if let Some(previous) = current_hash.filter(|previous| *previous != hash) {
            sqlx::query("DELETE FROM inertiaui_push_devices WHERE owner=? AND endpoint_hash=?")
                .bind(owner)
                .bind(previous)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("DELETE FROM inertiaui_push_devices WHERE owner=? AND id<>? AND id NOT IN
            (SELECT id FROM inertiaui_push_devices WHERE owner=? AND id<>? ORDER BY updated_at DESC,id DESC LIMIT 19)")
            .bind(owner).bind(id).bind(owner).bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(Some(hash))
    }

    pub async fn subscribed(
        &self,
        owner: &str,
        current_hash: Option<&str>,
    ) -> Result<bool, PushError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM inertiaui_push_devices WHERE owner=? AND endpoint_hash=?)",
        )
        .bind(owner)
        .bind(current_hash)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn unsubscribe(&self, owner: &str, endpoint: &str) -> Result<(), PushError> {
        if endpoint.is_empty() || endpoint.len() > 2048 {
            return Err(PushError::Validation(
                "endpoint",
                "An endpoint of at most 2048 bytes is required",
            ));
        }
        sqlx::query("DELETE FROM inertiaui_push_devices WHERE owner=? AND endpoint_hash=?")
            .bind(owner)
            .bind(fingerprint(endpoint.as_bytes()))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn remove_device(&self, owner: &str, id: i64) -> Result<(), PushError> {
        sqlx::query("DELETE FROM inertiaui_push_devices WHERE owner=? AND id=?")
            .bind(owner)
            .bind(id)
            .execute(&self.pool)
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
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let owner: Option<String> =
            sqlx::query_scalar("SELECT owner FROM inertiaui_push_devices WHERE endpoint_hash=?")
                .bind(current_hash)
                .fetch_optional(&mut *tx)
                .await?;
        let forget = signed_in_owner.is_none() || owner.as_deref() != signed_in_owner;
        if forget {
            sqlx::query("DELETE FROM inertiaui_push_devices WHERE endpoint_hash=?")
                .bind(current_hash)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(forget)
    }

    pub async fn devices(
        &self,
        owner: &str,
        current_hash: Option<&str>,
    ) -> Result<Vec<Device>, PushError> {
        let rows = sqlx::query("SELECT id,endpoint_hash,user_agent,updated_at FROM inertiaui_push_devices WHERE owner=? ORDER BY updated_at DESC,id DESC")
            .bind(owner).fetch_all(&self.pool).await?;
        let mut devices = Vec::with_capacity(rows.len());
        for row in rows {
            let agent = row.try_get::<Option<&str>, _>("user_agent")?.unwrap_or("");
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
            let ms: i64 = row.try_get("updated_at")?;
            let active_at = Timestamp::from_millisecond(ms)
                .map_err(|_| PushError::Payload)?
                .to_string();
            devices.push(Device {
                id: row.try_get("id")?,
                browser,
                platform,
                active_at,
                current: Some(row.try_get("endpoint_hash")?) == current_hash,
            });
        }
        Ok(devices)
    }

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
