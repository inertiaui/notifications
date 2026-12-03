use std::{future::Future, pin::Pin, time::Duration};

use futures_util::future::try_join_all;
use jiff::Timestamp;
use reqwest::{Client, redirect::Policy};
use serde::Serialize;
use serde_json::Value;
use url::Url;

use super::{PushError, PushPayload, PushService, encrypt};
use crate::db::{Row, query};
use crate::store::InboxStore;

/// One encrypted message ready for a push service.
pub struct PushRequest {
    /// The subscription's push service URL.
    pub endpoint: Url,
    /// The payload, encrypted for the browser with the `aes128gcm` content coding (RFC 8291).
    pub body: Vec<u8>,
    /// The VAPID `Authorization` header.
    pub authorization: String,
    /// How long the push service keeps an undelivered push, in seconds, sent as the `TTL` header.
    pub ttl: u32,
    /// The `Topic` header, which replaces an undelivered push of the same notification.
    pub topic: String,
}

impl std::fmt::Debug for PushRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PushRequest")
            .field("endpoint", &crate::Redacted)
            .field("body", &format_args!("{} bytes", self.body.len()))
            .field("authorization", &crate::Redacted)
            .field("ttl", &self.ttl)
            .field("topic", &self.topic)
            .finish()
    }
}

/// A push service's answer to a [`PushRequest`].
#[derive(Debug)]
pub struct PushResponse {
    /// The HTTP status code.
    pub status: u16,
    /// The reason the push service gave for refusing the push, or `None` when it accepted it.
    pub reason: Option<String>,
}

/// The future of [`PushTransport::post`]: the push service's answer, or an error message
/// when it could not be reached.
pub type PushFuture<'a> = Pin<Box<dyn Future<Output = Result<PushResponse, String>> + Send + 'a>>;

/// Applications and tests can supply a transport without giving it browser secrets or plaintext.
pub trait PushTransport: Send + Sync {
    /// Send the request to its push service and return the answer.
    fn post(&self, request: PushRequest) -> PushFuture<'_>;
}

pub(super) struct HttpTransport(Client);

impl HttpTransport {
    pub(super) fn new() -> Result<Self, PushError> {
        let roots =
            rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls = rustls::ClientConfig::builder_with_provider(
            rustls::crypto::ring::default_provider().into(),
        )
        .with_safe_default_protocol_versions()
        .map_err(|_| PushError::HttpClient)?
        .with_root_certificates(roots)
        .with_no_client_auth();
        let http = Client::builder()
            .tls_backend_preconfigured(tls)
            .timeout(Duration::from_secs(10))
            .https_only(true)
            .redirect(Policy::none())
            .build()
            .map_err(|_| PushError::HttpClient)?;
        Ok(Self(http))
    }
}

impl PushTransport for HttpTransport {
    fn post(&self, request: PushRequest) -> PushFuture<'_> {
        Box::pin(async move {
            let mut response = self
                .0
                .post(request.endpoint)
                .header("Content-Type", "application/octet-stream")
                .header("Content-Encoding", "aes128gcm")
                .header("Urgency", "normal")
                .header("TTL", request.ttl)
                .header("Topic", request.topic)
                .header("Authorization", request.authorization)
                .body(request.body)
                .send()
                .await
                .map_err(|_| "The push service could not be reached".to_owned())?;
            let status = response.status();
            let reason = if status.is_success() {
                None
            } else {
                // Refusals are generally short JSON or text. Bound diagnostics from remote services.
                let mut bytes = Vec::new();
                while bytes.len() < 4096 {
                    let Ok(Some(chunk)) = response.chunk().await else {
                        break;
                    };
                    let end = chunk.len().min(4096 - bytes.len());
                    bytes.extend_from_slice(&chunk[..end]);
                }
                let json = serde_json::from_slice::<Value>(&bytes).unwrap_or_default();
                let text = String::from_utf8_lossy(&bytes);
                let mut reason = ["/reason", "/message", "/error/message"]
                    .iter()
                    .find_map(|path| json.pointer(path).and_then(Value::as_str))
                    .unwrap_or(&text)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if reason.is_empty() {
                    reason = status.canonical_reason().unwrap_or("Push refused").into();
                }
                Some(reason.chars().take(200).collect())
            };
            Ok(PushResponse {
                status: status.as_u16(),
                reason,
            })
        })
    }
}

/// The outcome of a push to one device.
#[derive(Debug, Serialize)]
pub struct DeliveryResult {
    /// The ID of the device, as listed by [`PushService::devices`].
    pub device_id: i64,
    /// The HTTP status the push service answered with, or `None` when nothing was sent.
    pub status: Option<u16>,
    /// The reason the push service gave, or the reason nothing was sent.
    pub reason: Option<String>,
    /// Whether the device was removed because its subscription expired or the push service
    /// answered 404 or 410.
    pub removed: bool,
}
impl DeliveryResult {
    /// Return whether the push service accepted the push with a 2xx status.
    pub fn delivered(&self) -> bool {
        self.status.is_some_and(|s| (200..300).contains(&s))
    }
}

impl PushService {
    /// Sends to all of the owner's current devices and reports each service's response.
    pub async fn send(
        &self,
        owner: &str,
        payload: &PushPayload,
    ) -> Result<Vec<DeliveryResult>, PushError> {
        let devices = query("SELECT id, revision, endpoint, p256dh, auth, expires_at, vapid_key FROM inertiaui_push_devices WHERE owner=? ORDER BY id")
            .bind(owner).fetch_all(&self.pool).await?;
        if devices.is_empty() {
            return Ok(Vec::new());
        }
        let json = payload.to_json()?;
        let topic = payload.topic();
        let now = Timestamp::now();
        try_join_all(
            devices
                .into_iter()
                .map(|device| self.send_one(owner, device, &json, &topic, now)),
        )
        .await
    }

    async fn send_one(
        &self,
        owner: &str,
        device: Row,
        json: &str,
        topic: &str,
        now: Timestamp,
    ) -> Result<DeliveryResult, PushError> {
        let id: i64 = device.try_get("id")?;
        let revision: i64 = device.try_get("revision")?;
        let expires_at: Option<i64> = device.try_get("expires_at")?;
        let vapid: &str = device.try_get("vapid_key")?;
        let mut result = DeliveryResult {
            device_id: id,
            status: None,
            reason: None,
            removed: false,
        };
        let expired = expires_at.is_some_and(|expires| expires < now.as_millisecond());
        if expired {
            result.reason = Some("The subscription expired.".into());
        } else if let Ok(endpoint) = self.config.endpoint(device.try_get("endpoint")?) {
            if vapid != self.config.vapid.public_key() {
                result.reason =
                    Some("The browser subscribed with another VAPID public key.".into());
            } else {
                let body = encrypt(
                    json.as_bytes(),
                    device.try_get("p256dh")?,
                    device.try_get("auth")?,
                )?;
                let authorization = self
                    .config
                    .vapid
                    .authorization(&endpoint, now.as_second() + 43200)?;
                let request = PushRequest {
                    endpoint,
                    body,
                    authorization,
                    ttl: self.config.ttl,
                    topic: topic.into(),
                };
                match self.transport.post(request).await {
                    Ok(response) => {
                        result.status = Some(response.status);
                        result.reason = response.reason;
                    }
                    Err(reason) => result.reason = Some(reason),
                }
            }
        } else {
            result.reason =
                Some("The push service is no longer listed in the push configuration.".into());
        }
        if expired || matches!(result.status, Some(404 | 410)) {
            // A browser may renew or transfer this endpoint while the service answers.
            result.removed =
                query("DELETE FROM inertiaui_push_devices WHERE id=? AND owner=? AND revision=?")
                    .bind(id)
                    .bind(owner)
                    .bind(revision)
                    .execute(&self.pool)
                    .await?
                    != 0;
        }
        Ok(result)
    }

    /// Schedules the push after the inbox record commits. Stored payloads survive restarts.
    pub async fn enqueue(
        &self,
        owner: &str,
        delivery_id: &str,
        payload: &PushPayload,
        delay_minutes: u32,
    ) -> Result<bool, PushError> {
        let inbox = InboxStore::new(self.pool.clone());
        let Some(stored) = inbox.lookup(owner, delivery_id).await? else {
            return Ok(false);
        };
        let eligible = !stored.read
            && !stored.archived
            && !stored.superseded
            && !stored.quiet
            && !stored.throttled;
        let due = Timestamp::now().as_second() + i64::from(delay_minutes) * 60;
        let json = serde_json::to_string(payload).map_err(|_| PushError::Payload)?;
        // A NULL payload is a receipt, including when there was no device. An
        // inbox replay should never re-create an already consumed push.
        let queued: Option<bool> = query(
            "INSERT INTO inertiaui_push_jobs(owner, delivery_id, payload, due_at)
             SELECT ?,?,CASE WHEN ? AND EXISTS(SELECT 1 FROM inertiaui_push_devices WHERE owner=?) THEN ? END,?
             WHERE EXISTS(SELECT 1 FROM iun_delivery_ids WHERE owner=? AND delivery=?)
             ON CONFLICT(owner,delivery_id) DO NOTHING RETURNING payload IS NOT NULL",
        )
        .bind(owner).bind(delivery_id).bind(eligible).bind(owner).bind(json).bind(due).bind(owner).bind(delivery_id)
        .fetch_optional_scalar(&self.pool).await?;
        Ok(queued.unwrap_or(false))
    }

    /// Processes a bounded number of due notifications. Expired claims can be retried after a worker crash.
    pub async fn deliver_due(
        &self,
        inbox: &InboxStore,
        limit: u32,
    ) -> Result<Vec<DeliveryResult>, PushError> {
        let mut results = Vec::new();
        for _ in 0..limit {
            let now = Timestamp::now().as_second();
            // On PostgreSQL, a second worker skips the job the first one is claiming.
            let skip_locked = self.pool.dialect().pick("", " FOR UPDATE SKIP LOCKED");
            let job = query(&format!("UPDATE inertiaui_push_jobs SET lease_until=?, attempts=attempts+1 WHERE id=(
                SELECT id FROM inertiaui_push_jobs WHERE payload IS NOT NULL AND due_at<=? AND lease_until<=? ORDER BY due_at,id LIMIT 1{skip_locked}
            ) RETURNING id,owner,delivery_id,payload,attempts"))
                .bind(now+120).bind(now).bind(now).fetch_optional(&self.pool).await?;
            let Some(job) = job else { break };
            let owner: &str = job.try_get("owner")?;
            let delivery_id: &str = job.try_get("delivery_id")?;
            let stored = inbox.lookup(owner, delivery_id).await?;
            if stored.is_some_and(|item| !item.read && !item.archived && !item.superseded) {
                let payload: PushPayload = serde_json::from_str(job.try_get("payload")?)
                    .map_err(|_| PushError::Payload)?;
                results.extend(self.send(owner, &payload).await?);
            }
            query("UPDATE inertiaui_push_jobs SET payload=NULL,lease_until=0 WHERE id=? AND attempts=?")
                .bind(job.try_get::<i64>("id")?)
                .bind(job.try_get::<i64>("attempts")?)
                .execute(&self.pool)
                .await?;
        }
        Ok(results)
    }
}
