use std::{future::Future, pin::Pin, time::Duration};

use futures_util::future::try_join_all;
use jiff::Timestamp;
use laravel::db::{self, col, values};
use reqwest::{Client, redirect::Policy};
use serde::Serialize;
use serde_json::Value;
use url::Url;

use super::{PushError, PushPayload, PushService, encrypt};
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
        // rustls deprecates its ring provider because ring has no post-quantum key exchange. Laravel
        // Rust installs the same provider as the application's default.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let tls = rustls::ClientConfig::builder_with_provider(provider.into())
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

/// A subscribed browser, with the keys that encrypt its pushes.
#[derive(db::FromRow)]
struct DeviceKeys {
    id: i64,
    revision: i64,
    endpoint: String,
    p256dh: Vec<u8>,
    auth: Vec<u8>,
    expires_at: Option<i64>,
    vapid_key: String,
}

/// A queued push that a worker claimed.
#[derive(db::FromRow)]
struct Job {
    id: i64,
    owner: String,
    delivery_id: String,
    payload: String,
    attempts: i64,
}

impl PushService {
    /// Sends to all of the owner's current devices and reports each service's response.
    pub async fn send(
        &self,
        owner: &str,
        payload: &PushPayload,
    ) -> Result<Vec<DeliveryResult>, PushError> {
        let devices = crate::table("inertiaui_push_devices")
            .select([
                "id",
                "revision",
                "endpoint",
                "p256dh",
                "auth",
                "expires_at",
                "vapid_key",
            ])
            .filter(col("owner").eq(owner))
            .order_by("id")
            .get::<DeviceKeys>()
            .await?;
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
        device: DeviceKeys,
        json: &str,
        topic: &str,
        now: Timestamp,
    ) -> Result<DeliveryResult, PushError> {
        let mut result = DeliveryResult {
            device_id: device.id,
            status: None,
            reason: None,
            removed: false,
        };
        let expired = device
            .expires_at
            .is_some_and(|expires| expires < now.as_millisecond());
        if expired {
            result.reason = Some("The subscription expired.".into());
        } else if let Ok(endpoint) = self.config.endpoint(&device.endpoint) {
            if device.vapid_key != self.config.vapid.public_key() {
                result.reason =
                    Some("The browser subscribed with another VAPID public key.".into());
            } else {
                let body = encrypt(json.as_bytes(), &device.p256dh, &device.auth)?;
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
            let removed = crate::write(async || {
                crate::table("inertiaui_push_devices")
                    .filter(
                        col("id").eq(device.id)
                            & col("owner").eq(owner)
                            & col("revision").eq(device.revision),
                    )
                    .delete()
                    .await
            })
            .await?;
            result.removed = removed != 0;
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
        let Some(stored) = InboxStore::new().lookup(owner, delivery_id).await? else {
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
        Ok(crate::write(async || {
            let delivered = crate::table("iun_delivery_ids")
                .filter(col("owner").eq(owner) & col("delivery").eq(delivery_id))
                .exists()
                .await?;
            let queued = crate::table("inertiaui_push_jobs")
                .filter(col("owner").eq(owner) & col("delivery_id").eq(delivery_id))
                .exists()
                .await?;
            if !delivered || queued {
                return Ok(false);
            }
            let push = eligible
                && crate::table("inertiaui_push_devices")
                    .filter(col("owner").eq(owner))
                    .exists()
                    .await?;
            crate::table("inertiaui_push_jobs")
                .insert(values! {
                    owner: owner,
                    delivery_id: delivery_id,
                    payload: push.then_some(json.as_str()),
                    due_at: due,
                })
                .await?;
            Ok::<_, laravel::Error>(push)
        })
        .await?)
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
            let job = crate::write(async || {
                let Some(job) = crate::table("inertiaui_push_jobs")
                    .select(["id", "owner", "delivery_id", "payload", "attempts"])
                    .filter(
                        !col("payload").is_null()
                            & col("due_at").le(now)
                            & col("lease_until").le(now),
                    )
                    .order_by("due_at")
                    .order_by("id")
                    .first::<Job>()
                    .await?
                else {
                    return Ok(None);
                };
                crate::table("inertiaui_push_jobs")
                    .filter(col("id").eq(job.id))
                    .update(values! { lease_until: now + 120, attempts: job.attempts + 1 })
                    .await?;
                Ok::<_, laravel::Error>(Some(Job {
                    attempts: job.attempts + 1,
                    ..job
                }))
            })
            .await?;
            let Some(job) = job else { break };
            let stored = inbox.lookup(&job.owner, &job.delivery_id).await?;
            if stored.is_some_and(|item| !item.read && !item.archived && !item.superseded) {
                let payload: PushPayload =
                    serde_json::from_str(&job.payload).map_err(|_| PushError::Payload)?;
                results.extend(self.send(&job.owner, &payload).await?);
            }
            crate::write(async || {
                crate::table("inertiaui_push_jobs")
                    .filter(col("id").eq(job.id) & col("attempts").eq(job.attempts))
                    .update(values! { payload: None::<String>, lease_until: 0 })
                    .await
            })
            .await?;
        }
        Ok(results)
    }
}
