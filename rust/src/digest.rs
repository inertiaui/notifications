//! Durable digest delivery. The host supplies its mail or custom channel sender to `send_due`.
//! A failed channel stays queued while other recipients and channels continue.
use std::collections::{BTreeSet, HashSet};
use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use futures_util::future::{Either, select};

use jiff::Timestamp;
use laravel::db::{self, Driver, Expr, col, values};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::preferences::{
    Frequency, PreferenceConfig, PreferenceError, PreferenceStore, StoredPreferences,
};
use crate::store::InboxStore;

/// A notification to hold for a digest on one delivery channel.
#[derive(Clone, Debug)]
pub struct DigestMessage {
    /// The stable delivery ID. Routing the same ID again on a channel stores nothing new.
    pub id: String,
    /// The notification type, such as `CommentPosted`.
    pub kind: String,
    /// The message content, used when the inbox has no entry for the notification.
    pub data: Value,
    /// Whether to leave the item out once the recipient has read its inbox entry.
    pub unless_read: bool,
    /// Whether the notification went to the inbox. The item is left out once its inbox entry is
    /// deleted or retracted.
    pub in_inbox: bool,
}

/// What an external channel should do with a notification.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeliveryDecision {
    /// Send the notification on the channel now.
    Send,
    /// Skip the channel for this notification.
    Disabled,
    /// The digest queue holds the notification for later delivery.
    Held,
}

/// A held notification in a digest batch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DigestItem {
    /// The delivery ID. Use it as an idempotency key with an external provider.
    pub id: String,
    /// The notification type, such as `CommentPosted`. Serialized as `type`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The preference category key.
    pub category: String,
    /// The delivery channel that the item waited for, such as `mail`.
    pub channel: String,
    /// The message content: the latest inbox content when the inbox has the notification,
    /// otherwise the content that was held.
    pub data: Value,
    /// The history of the inbox entry when it collapsed several notifications or replaced one by
    /// key, such as its `ids` and `actors`.
    pub collapsed: Option<Value>,
    /// When the notification was held.
    pub created_at: Timestamp,
}

/// The recipient's due items on one delivery channel, in delivery order.
#[derive(Clone, Debug)]
pub struct DigestBatch {
    /// The recipient's owner key, as returned by `Recipient::owner()`.
    pub owner: String,
    /// The delivery channel, such as `mail`. Dispatch the batch to the transport for this channel.
    pub channel: String,
    /// The items to send, oldest first.
    pub items: Vec<DigestItem>,
}

impl DigestBatch {
    /// Categories follow application order, with newest messages first within a category.
    pub fn sections<'a>(
        &'a self,
        cfg: &'a PreferenceConfig,
    ) -> Vec<(&'a str, Vec<&'a DigestItem>)> {
        let mut sections = indexmap::IndexMap::<&str, Vec<&DigestItem>>::new();
        for item in self.items.iter().rev() {
            sections.entry(&item.category).or_default().push(item);
        }
        sections.sort_by_key(|k, _| cfg.categories.get_index_of(*k).unwrap_or(usize::MAX));
        sections
            .into_iter()
            .map(|(key, items)| {
                (
                    cfg.category(Some(key))
                        .and_then(|c| c.label.as_deref())
                        .unwrap_or(key),
                    items,
                )
            })
            .collect()
    }
}

/// Addresses and branding for the default multipart digest email.
#[derive(Debug)]
pub struct DigestMailOptions<'a> {
    /// The application name in the footer.
    pub app_name: &'a str,
    /// The base URL for relative links. Links that do not resolve to an `http` or `https` URL
    /// with a host are left out.
    pub origin: &'a url::Url,
    /// The inbox page, absolute or relative to `origin`. `None` leaves out the link.
    pub inbox_url: Option<&'a str>,
    /// The preferences page, absolute or relative to `origin`. `None` leaves out the link.
    pub preferences_url: Option<&'a str>,
}

/// A rendered digest email.
#[derive(Debug)]
pub struct DigestMail {
    /// The subject, such as "You have 5 new notifications".
    pub subject: String,
    /// The plain text body.
    pub text: String,
    /// The HTML body, with notification content escaped.
    pub html: String,
}

fn escaped(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn safe_link(origin: &url::Url, value: Option<&str>) -> Option<String> {
    let url = origin.join(value.filter(|v| !v.is_empty())?).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.has_host()).then(|| url.to_string())
}

impl DigestItem {
    fn text(&self, scope: &crate::inbox::InboxScope, field: &str) -> String {
        let mut replacements = self.data["translate"][field]
            .as_object()
            .cloned()
            .unwrap_or_default();
        if field == "title" {
            let recent = self.collapsed.as_ref().and_then(|v| v["actors"].as_array());
            let first = recent
                .and_then(|list| list.first())
                .unwrap_or(&self.data["actor"])["name"]
                .as_str()
                .unwrap_or_default();
            let count = self
                .collapsed
                .as_ref()
                .and_then(|v| v["actor_keys"].as_array())
                .map_or(0, Vec::len);
            let actors = if first.is_empty() {
                String::new()
            } else if count > 2 {
                scope.text(
                    ":name and :count others",
                    &serde_json::Map::from_iter([
                        ("name".into(), Value::from(first)),
                        ("count".into(), Value::from(count - 1)),
                    ]),
                )
            } else if let Some(other) = recent
                .and_then(|a| a.get(1))
                .and_then(|a| a["name"].as_str())
            {
                scope.text(
                    ":name and :other",
                    &serde_json::Map::from_iter([
                        ("name".into(), Value::from(first)),
                        ("other".into(), Value::from(other)),
                    ]),
                )
            } else {
                first.to_string()
            };
            replacements.entry("actors").or_insert(Value::from(actors));
        }
        scope.text(self.data[field].as_str().unwrap_or_default(), &replacements)
    }
}

impl DigestBatch {
    /// Render the default digest email, with times in the recipient's timezone and text translated
    /// through `scope`. `now` decides whether an item shows its time, weekday or date.
    pub fn mail(
        &self,
        cfg: &PreferenceConfig,
        stored: &StoredPreferences,
        scope: &crate::inbox::InboxScope,
        options: &DigestMailOptions<'_>,
        now: Timestamp,
    ) -> DigestMail {
        let tz = stored.timezone(cfg);
        let today = tz.to_datetime(now).date();
        let count = self.items.len();
        let noun = if count == 1 {
            "notification"
        } else {
            "notifications"
        };
        let replacements = serde_json::Map::from_iter([("count".into(), Value::from(count))]);
        let subject = scope.text(&format!("You have :count new {noun}"), &replacements);
        let heading = scope.text(&format!(":count new {noun}"), &replacements);
        let sections = self.sections(cfg);
        let mut text = heading.clone();
        let mut html = format!("<h1>{}</h1>", escaped(&heading));

        if sections.len() > 1 {
            let mut labels: Vec<_> = sections
                .iter()
                .map(|(key, items)| {
                    scope.text(
                        ":count in :category",
                        &serde_json::Map::from_iter([
                            ("count".into(), Value::from(items.len())),
                            ("category".into(), Value::from((scope.translate)(key))),
                        ]),
                    )
                })
                .collect();
            let last = labels.pop().expect("multiple sections");
            let lead = format!("{} {} {last}.", labels.join(", "), (scope.translate)("and"));
            text.push_str(&format!("\n{lead}"));
            html.push_str(&format!("<p>{}</p>", escaped(&lead)));
        }
        for (label, items) in sections {
            let label = format!("{} ({})", (scope.translate)(label), items.len());
            text.push_str(&format!("\n\n{label}"));
            html.push_str(&format!("<h2>{}</h2><ul>", escaped(&label)));
            for item in items {
                let date = tz.to_datetime(item.created_at);
                let days = today.duration_since(date.date()).as_secs() / 86_400;
                let date_format = match days {
                    0 => "%l:%M %p",
                    1..=6 => "%a %l:%M %p",
                    _ => "%b %e, %Y",
                };
                let time = date
                    .strftime(date_format)
                    .to_string()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let title = item.text(scope, "title");
                let body = item.text(scope, "body");
                let link = safe_link(options.origin, item.data["url"].as_str());
                text.push_str(&format!("\n{title} ({time})"));
                let heading = match &link {
                    Some(url) => format!("<a href=\"{}\">{}</a>", escaped(url), escaped(&title)),
                    None => escaped(&title),
                };
                html.push_str(&format!("<li>{heading} <small>{}</small>", escaped(&time)));
                if !body.is_empty() {
                    text.push_str(&format!("\n{body}"));
                    html.push_str(&format!("<p>{}</p>", escaped(&body)));
                }
                if let Some(url) = link {
                    text.push_str(&format!("\n{url}"));
                }
                if let Some(url) = safe_link(options.origin, item.data["image"].as_str()) {
                    html.push_str(&format!("<img src=\"{}\" alt=\"\">", escaped(&url)));
                }
                html.push_str("</li>");
            }
            html.push_str("</ul>");
        }
        let add_link = |text: &mut String, html: &mut String, label: &str, url: Option<&str>| {
            if let Some(url) = safe_link(options.origin, url) {
                let label = (scope.translate)(label);
                text.push_str(&format!("\n\n{label}: {url}"));
                html.push_str(&format!(
                    "<p><a href=\"{}\">{}</a></p>",
                    escaped(&url),
                    escaped(&label)
                ));
            }
        };
        add_link(
            &mut text,
            &mut html,
            "View all notifications",
            options.inbox_url,
        );
        let footer = scope.text(
            "You receive this digest because of your notification preferences at :app.",
            &serde_json::Map::from_iter([("app".into(), Value::from(options.app_name))]),
        );
        text.push_str(&format!("\n\n{footer}"));
        html.push_str(&format!("<p>{}</p>", escaped(&footer)));
        add_link(
            &mut text,
            &mut html,
            "Manage your preferences",
            options.preferences_url,
        );
        DigestMail {
            subject,
            text,
            html,
        }
    }
}

/// The outcome of one `send_due` run.
#[derive(Default, Debug)]
pub struct DigestReport {
    /// The number of recipients with at least one batch sent.
    pub recipients_sent: usize,
    /// Failed batches, with owner, channel and the sender's error, or the error that stopped the batch
    /// before it was sent. These groups remain queued.
    pub failures: Vec<(String, String, String)>,
}

/// Return the next digest time for `frequency` from `at`, in the recipient's timezone. Instant
/// returns `at`, hourly the start of the next hour, and daily and weekly the next `digest_time`
/// (on `digest_weekday` for weekly).
pub fn next_digest(
    cfg: &PreferenceConfig,
    stored: &StoredPreferences,
    frequency: Frequency,
    at: Timestamp,
) -> Result<Timestamp, PreferenceError> {
    if frequency == Frequency::Instant {
        return Ok(at);
    }
    let tz = stored.timezone(cfg);
    let local = tz.to_datetime(at);
    if frequency == Frequency::Hourly {
        let elapsed = i64::from(local.time().minute()) * 60 + i64::from(local.time().second());
        return Ok(Timestamp::from_second(at.as_second() - elapsed + 3600)?);
    }
    let mut date = local.date();
    loop {
        if frequency == Frequency::Daily || date.weekday() == cfg.digest_weekday {
            let time = tz.to_timestamp(date.to_datetime(cfg.digest_time))?;
            if time >= at {
                return Ok(time);
            }
        }
        date = date.tomorrow()?;
    }
}

pub(crate) async fn reschedule(
    owner: &str,
    cfg: &PreferenceConfig,
    before: &StoredPreferences,
    after: &StoredPreferences,
    schedule_changed: bool,
    now: Timestamp,
) -> Result<(), PreferenceError> {
    let tz_changed = before.timezone(cfg) != after.timezone(cfg);
    let held = crate::table("inertia_notification_digests")
        .select(["category", "digest_at"])
        .distinct()
        .filter(col("owner").eq(owner))
        .get::<(String, i64)>()
        .await?;
    for (category, original) in held {
        let frequency = after.frequency(cfg, &category);
        let reset = tz_changed || before.frequency(cfg, &category) != frequency;
        if !reset && !schedule_changed {
            continue;
        }
        let previous = Timestamp::from_millisecond(original)?;
        let digest_at = if reset {
            next_digest(cfg, after, frequency, now)?
        } else {
            previous
        };
        let send_at = after.delivery_time(cfg, digest_at.max(now))?;
        crate::table("inertia_notification_digests")
            .filter(
                col("owner").eq(owner)
                    & col("category").eq(&category)
                    & col("digest_at").eq(original),
            )
            .update(values! {
                digest_at: digest_at.as_millisecond(),
                send_at: send_at.as_millisecond(),
            })
            .await?;
    }
    Ok(())
}

/// The database's own clock in Unix milliseconds. Claims expire by it, so a worker whose clock is
/// ahead can't take over another worker's batch.
fn clock() -> laravel::Result<Expr> {
    Ok(match crate::connection()?.driver() {
        Driver::Sqlite => db::raw!("cast(unixepoch('subsec') * 1000 as integer)"),
        Driver::Postgres => {
            db::raw!("cast(floor(extract(epoch from clock_timestamp()) * 1000) as bigint)")
        }
        Driver::MySql | Driver::MariaDb => {
            db::raw!("cast(floor(unix_timestamp(now(3)) * 1000) as signed)")
        }
    }
    .into())
}

/// A held notification as the claim reads it.
#[derive(db::FromRow)]
struct HeldRow {
    notification_id: String,
    kind: String,
    category: String,
    data: String,
    unless_read: bool,
    in_inbox: bool,
    created_at: i64,
}

/// The queue of deliveries held for digests, notification hours and pauses, on the application's
/// default database connection or the one that
/// [`CenterConfig::connection`](crate::CenterConfig::connection) names.
#[derive(Clone, Debug)]
pub struct DigestQueue {
    lease_millis: u32,
}

impl Default for DigestQueue {
    fn default() -> Self {
        Self::new()
    }
}

enum BatchDelivery {
    Empty,
    Sent,
    Failed(String),
}

impl DigestQueue {
    /// Create a queue. The [`migrations`](crate::migrations) create its table.
    pub fn new() -> Self {
        Self {
            lease_millis: 300_000,
        }
    }

    /// Check channel preferences and hold eligible notifications. Reusing an ID on retry is idempotent.
    pub async fn route(
        &self,
        owner: &str,
        cfg: &PreferenceConfig,
        category: Option<&str>,
        channel: &str,
        message: Option<&DigestMessage>,
        now: Timestamp,
    ) -> Result<DeliveryDecision, PreferenceError> {
        crate::write(async || {
            let stored = PreferenceStore::load(owner).await?;
            if !stored.allows(cfg, category, channel) {
                return Ok(DeliveryDecision::Disabled);
            }
            let Some((key, definition)) =
                category.and_then(|key| cfg.category(Some(key)).map(|d| (key, d)))
            else {
                return Ok(DeliveryDecision::Send);
            };
            let Some(message) = message.filter(|_| cfg.holds_channel(definition, channel)) else {
                return Ok(DeliveryDecision::Send);
            };
            let frequency = stored.frequency(cfg, key);
            if frequency == Frequency::Instant && !stored.silences(cfg, Some(key), now) {
                return Ok(DeliveryDecision::Send);
            }
            let digest_at = next_digest(cfg, &stored, frequency, now)?;
            let send_at = stored.delivery_time(cfg, digest_at)?;
            let held = crate::table("inertia_notification_digests").filter(
                col("owner").eq(owner)
                    & col("notification_id").eq(&message.id)
                    & col("channel").eq(channel),
            );
            if !held.exists().await? {
                crate::table("inertia_notification_digests")
                    .insert(values! {
                        owner: owner,
                        notification_id: message.id.as_str(),
                        kind: message.kind.as_str(),
                        category: key,
                        channel: channel,
                        data: db::Value::json(&message.data),
                        unless_read: message.unless_read,
                        in_inbox: message.in_inbox,
                        digest_at: digest_at.as_millisecond(),
                        send_at: send_at.as_millisecond(),
                        created_at: now.as_millisecond(),
                    })
                    .await?;
            }
            Ok(DeliveryDecision::Held)
        })
        .await
    }

    /// Remove outstanding deliveries for a deleted account.
    pub async fn forget(&self, owner: &str) -> Result<u64, PreferenceError> {
        Ok(crate::write(async || {
            crate::table("inertia_notification_digests")
                .filter(col("owner").eq(owner))
                .delete()
                .await
        })
        .await?)
    }

    /// Dispatch each due recipient/channel batch outside the write transaction. An active worker renews
    /// its claim while assembling and sending a batch. A stopped worker's claim expires after five minutes.
    /// Use the item IDs as idempotency keys when integrating an external provider.
    pub async fn send_due<F, Fut>(
        &self,
        cfg: &PreferenceConfig,
        inbox: &InboxStore,
        now: Timestamp,
        mut send: F,
    ) -> Result<DigestReport, PreferenceError>
    where
        F: FnMut(DigestBatch) -> Fut,
        Fut: Future<Output = Result<(), String>>,
    {
        let groups = crate::table("inertia_notification_digests")
            .select(["owner", "channel"])
            .distinct()
            .filter(col("send_at").le(now.as_millisecond()))
            .filter(col("lease_until").is_null() | col("lease_until").le(clock()?))
            .order_by("owner")
            .order_by("channel")
            .get::<(String, String)>()
            .await?;
        let mut sent = BTreeSet::new();
        let mut failures = vec![];
        for (owner, channel) in groups {
            let token = Uuid::new_v4().to_string();
            let Some((stored, rows)) = self.claim(&owner, &channel, &token, cfg, now).await? else {
                continue;
            };
            let deliver = async {
                let mut messages = vec![];
                let mut shown = HashSet::new();
                for row in rows {
                    if !stored.allows(cfg, Some(&row.category), &channel) {
                        continue;
                    }
                    let id = row.notification_id;
                    let current = inbox.lookup(&owner, &id).await?;
                    if current.is_none() && row.in_inbox {
                        continue;
                    }
                    if let Some(current) = &current
                        && (current.superseded || (current.read && row.unless_read))
                    {
                        continue;
                    }
                    let row_id = current.as_ref().map(|v| v.row_id.as_str()).unwrap_or(&id);
                    if !shown.insert(row_id.to_owned()) {
                        continue;
                    }
                    let (data, collapsed) = match current {
                        Some(v) => (v.message.data(), v.collapsed),
                        None => (serde_json::from_str(&row.data)?, None),
                    };
                    messages.push(DigestItem {
                        id,
                        kind: row.kind,
                        category: row.category,
                        channel: channel.clone(),
                        data,
                        collapsed,
                        created_at: Timestamp::from_millisecond(row.created_at)?,
                    });
                }
                messages.reverse();
                if !messages.is_empty() {
                    let batch = DigestBatch {
                        owner: owner.clone(),
                        channel: channel.clone(),
                        items: messages,
                    };
                    Ok::<_, PreferenceError>(match send(batch).await {
                        Ok(()) => BatchDelivery::Sent,
                        Err(err) => BatchDelivery::Failed(err),
                    })
                } else {
                    Ok(BatchDelivery::Empty)
                }
            };
            let result = match select(pin!(deliver), pin!(self.renew(&token))).await {
                Either::Left((result, _)) => result,
                Either::Right((error, _)) => Err(error),
            };
            // A batch that fails, also on a database error, keeps its notifications for the next
            // run, and the other recipients' batches still go out in this one.
            let error = match result {
                Ok(BatchDelivery::Sent) => {
                    sent.insert(owner.clone());
                    None
                }
                Ok(BatchDelivery::Empty) => None,
                Ok(BatchDelivery::Failed(error)) => Some(error),
                Err(error) => Some(error.to_string()),
            };
            let claimed =
                crate::table("inertia_notification_digests").filter(col("lease").eq(&token));
            if let Some(error) = error {
                claimed
                    .update(values! { lease: None::<String>, lease_until: None::<i64> })
                    .await?;
                failures.push((owner, channel, error));
                continue;
            }
            claimed.delete().await?;
        }
        Ok(DigestReport {
            recipients_sent: sent.len(),
            failures,
        })
    }

    // Lease deadlines use the database clock so long sends and frozen application clocks cannot
    // cause a second worker to take over an active batch. Dropping this future stops renewal.
    async fn renew(&self, token: &str) -> PreferenceError {
        loop {
            tokio::time::sleep(Duration::from_millis(u64::from(self.lease_millis) / 3)).await;
            let renewed = match clock() {
                Ok(clock) => {
                    crate::table("inertia_notification_digests")
                        .filter(col("lease").eq(token))
                        .update(values! { lease_until: clock + i64::from(self.lease_millis) })
                        .await
                }
                Err(error) => Err(error),
            };
            match renewed {
                Ok(updated) if updated > 0 => {}
                Ok(_) => return laravel::Error::msg("Digest worker lost its claim").into(),
                Err(error) => return error.into(),
            }
        }
    }

    async fn claim(
        &self,
        owner: &str,
        channel: &str,
        token: &str,
        cfg: &PreferenceConfig,
        now: Timestamp,
    ) -> Result<Option<(StoredPreferences, Vec<HeldRow>)>, PreferenceError> {
        crate::write(async || {
            let stored = PreferenceStore::load(owner).await?;
            let next = stored.delivery_time(cfg, now)?;
            let ms = now.as_millisecond();
            let batch = || {
                crate::table("inertia_notification_digests")
                    .filter(col("owner").eq(owner) & col("channel").eq(channel))
            };
            if next > now {
                batch()
                    .filter(col("send_at").le(ms))
                    .filter(col("lease_until").is_null() | col("lease_until").le(clock()?))
                    .update(values! { send_at: next.as_millisecond() })
                    .await?;
                return Ok(None);
            }
            if batch()
                .filter(col("lease_until").gt(clock()?))
                .exists()
                .await?
            {
                return Ok(None);
            }
            batch()
                .filter(col("send_at").le(ms))
                .update(values! {
                    lease: token,
                    lease_until: clock()? + i64::from(self.lease_millis),
                })
                .await?;
            // Read `data` as text and parse it per batch, so a row that does not parse only holds
            // back its own recipient.
            let data = match crate::connection()?.driver() {
                Driver::MySql | Driver::MariaDb => db::raw!("cast(data as char)"),
                Driver::Postgres | Driver::Sqlite => db::raw!("cast(data as text)"),
            };
            let rows = crate::table("inertia_notification_digests")
                .select([
                    "notification_id",
                    "kind",
                    "category",
                    "unless_read",
                    "in_inbox",
                    "created_at",
                ])
                .add_select([data.alias("data")])
                .filter(col("lease").eq(token))
                .order_by(col("created_at").desc())
                .order_by(col("id").desc())
                .get::<HeldRow>()
                .await?;
            Ok((!rows.is_empty()).then_some((stored, rows)))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Category, PreferenceUpdate};

    #[laravel::test(app = crate::test_application)]
    async fn a_slow_sender_keeps_its_claim_without_blocking_other_work()
    -> Result<(), PreferenceError> {
        let queue = DigestQueue { lease_millis: 300 };
        let preferences = PreferenceStore::new();
        let inbox = InboxStore::new();
        let mut cfg = PreferenceConfig::default();
        cfg.categories.insert(
            "reports".into(),
            Category {
                digest: true,
                ..Default::default()
            },
        );
        let created = Timestamp::UNIX_EPOCH;
        let due = Timestamp::from_second(2 * 86_400)?;
        let changes = PreferenceUpdate {
            frequencies: [("reports".into(), Frequency::Daily)].into(),
            ..Default::default()
        };
        preferences
            .update("user", &cfg, changes.clone(), created)
            .await?;
        let msg = DigestMessage {
            id: "id".into(),
            kind: "Report".into(),
            data: Value::Null,
            unless_read: false,
            in_inbox: false,
        };
        queue
            .route("user", &cfg, Some("reports"), "mail", Some(&msg), created)
            .await?;

        let (ready, started) = tokio::sync::oneshot::channel();
        let (finish, release) = tokio::sync::oneshot::channel();
        let mut sender = Some((ready, release));
        let waiting = queue.send_due(&cfg, &inbox, due, |_| {
            let (ready, release) = sender.take().expect("only one batch");
            async move {
                ready.send(()).unwrap();
                release.await.unwrap();
                Ok(())
            }
        });
        let competing = async {
            started.await.unwrap();
            preferences.update("other", &cfg, changes, due).await?;
            // Wait through two lease periods. The simulated delivery clock of a different worker
            // can be arbitrarily far ahead: leases use the real database clock.
            tokio::time::sleep(Duration::from_millis(650)).await;
            let later = Timestamp::from_second(3 * 86_400)?;
            let skipped = queue
                .send_due(&cfg, &inbox, later, |_| async {
                    panic!("concurrent duplicate send")
                })
                .await?;
            finish.send(()).unwrap();
            Ok::<_, PreferenceError>(skipped.recipients_sent)
        };
        let (first, second) = tokio::time::timeout(
            Duration::from_secs(8),
            futures_util::future::join(waiting, competing),
        )
        .await
        .expect("unrelated writes must progress");
        assert_eq!(first?.recipients_sent, 1);
        assert_eq!(second?, 0);
        Ok(())
    }
}
