use std::future::{Future, ready};

use jiff::Timestamp;
use serde_json::{Value, json};
use url::Url;

use crate::{
    ANNOUNCEMENTS_CHANNEL, CenterError, InboxMessage, NotificationCenter, Recipient,
    announcement::Announcement,
    db::query,
    digest::{DeliveryDecision, DigestMessage},
    inbox::{DeliveryFlags, InboxScope, StoredDelivery},
    push::PushPayload,
    store::{ChangedItem, KeyChange, ReadNotification},
    toast::FlashedToasts,
};

impl InboxMessage {
    /// Minutes the application's queue should wait before checking this channel.
    pub fn read_delay(&self, channel: &str) -> Option<u32> {
        self.read_within.filter(|_| {
            self.waiting_channels
                .iter()
                .any(|waiting| waiting == channel)
        })
    }
}

impl StoredDelivery {
    fn can_enqueue_push(&self, id: &str) -> bool {
        let latest = self
            .collapsed
            .as_ref()
            .and_then(|history| history["ids"].as_array())
            .and_then(|ids| ids.last());
        self.message.push
            && !self.quiet
            && !self.throttled
            && !self.read
            && !self.archived
            && !self.superseded
            && latest.is_none_or(|latest| latest == id)
    }
}

#[derive(Clone, Copy)]
enum CommittedChange {
    Update,
    Retract,
    Result,
    Unsnooze,
}

impl CommittedChange {
    fn payload(self, row: &ChangedItem, scope: &InboxScope) -> Result<Value, CenterError> {
        if matches!(self, Self::Retract) {
            return Ok(json!({ "kind": "delete", "ids": [&row.id] }));
        }
        let item = row.localized(scope)?;
        if matches!(self, Self::Update) {
            return Ok(json!({ "kind": "update", "item": item }));
        }
        let mut change = json!({
            "kind": "item", "id": row.id, "readAt": item["readAt"], "seenAt": item["seenAt"],
            "archivedAt": item["archivedAt"], "snoozedUntil": item["snoozedUntil"], "result": item["result"],
        });
        if matches!(self, Self::Unsnooze) {
            change["item"] = item;
        }
        Ok(change)
    }
}

impl Recipient {
    /// Decode the pair written by `Recipient::owner` for background work.
    pub fn from_owner(owner: &str) -> Result<Self, CenterError> {
        let (kind, id): (String, String) = serde_json::from_str(owner)
            .map_err(|_| CenterError::Invalid("Invalid notification recipient owner key".into()))?;
        Ok(Self::new(kind, id))
    }
}

impl NotificationCenter {
    /// Mark a personal notification as read and seen. Returns true on the first read.
    /// When change broadcasts are enabled, notify the recipient's sessions after commit.
    pub async fn mark_as_read(&self, recipient: &Recipient, id: &str) -> Result<bool, CenterError> {
        Ok(self
            .read_notification(recipient, id, None)
            .await?
            .is_some_and(|item| item.change.is_some()))
    }

    pub(crate) async fn read_notification(
        &self,
        recipient: &Recipient,
        id: &str,
        socket: Option<&str>,
    ) -> Result<Option<ReadNotification>, CenterError> {
        let scope = self.scope(recipient).await?;
        let item = self.inbox.read_personal(&scope, id).await?;
        if self.config.broadcast_changes
            && let Some(change) = item.as_ref().and_then(|item| item.change.as_ref())
        {
            self.changed(recipient, &scope, socket, change).await?;
        }
        Ok(item)
    }

    pub(crate) async fn changed(
        &self,
        recipient: &Recipient,
        scope: &InboxScope,
        socket: Option<&str>,
        change: &Value,
    ) -> Result<Value, CenterError> {
        let payload = json!({"change": change, "counts": self.inbox.summary(scope).await?});
        if self.config.broadcast_changes {
            self.emit(
                recipient.channel(),
                "inertiaui.inbox.changed",
                payload.clone(),
                socket.map(str::to_owned),
            );
        }
        Ok(payload)
    }

    async fn thread_muted(&self, owner: &str, message: &InboxMessage) -> Result<bool, CenterError> {
        let Some(group) = &message.group else {
            return Ok(false);
        };
        let category = self
            .config
            .preferences
            .category(message.category.as_deref());
        if message.mention || category.is_some_and(|c| c.locked) || !self.config.offers("mute") {
            return Ok(false);
        }
        Ok(self.inbox.muted(owner, group).await?)
    }

    /// Record the inbox channel and dispatch its arrival and push after the store commits.
    /// An accepted replay returns the stored item without alerting the recipient again.
    /// A disabled, muted or conflicting delivery returns `None`.
    pub async fn deliver(
        &self,
        recipient: &Recipient,
        id: &str,
        kind: &str,
        message: &InboxMessage,
    ) -> Result<Option<Value>, CenterError> {
        self.deliver_inner(recipient, id, kind, message, None).await
    }

    /// Deliver during an HTTP request. The authenticated recipient and the session-backed
    /// toast queue come from the request extensions installed by the host and toast middleware.
    pub async fn deliver_in_request(
        &self,
        recipient: &Recipient,
        id: &str,
        kind: &str,
        message: &InboxMessage,
        extensions: &http::Extensions,
    ) -> Result<Option<Value>, CenterError> {
        let flashed = extensions
            .get::<Recipient>()
            .filter(|user| user.kind == recipient.kind && user.id == recipient.id)
            .and_then(|_| extensions.get::<FlashedToasts>());
        self.deliver_inner(recipient, id, kind, message, flashed)
            .await
    }

    async fn deliver_inner(
        &self,
        recipient: &Recipient,
        id: &str,
        kind: &str,
        message: &InboxMessage,
        flashed: Option<&FlashedToasts>,
    ) -> Result<Option<Value>, CenterError> {
        message.validate()?;
        let owner = recipient.owner();
        let config = &self.config.preferences;
        let prefs = self.preferences.get(&owner).await?;
        let category = message.category.as_deref();
        if !prefs.allows(config, category, "inbox") || self.thread_muted(&owner, message).await? {
            return Ok(None);
        }

        let quiet = prefs.silences(config, category, Timestamp::now());
        let scope = self.scope_with(recipient, &prefs);
        let throttle = category.and_then(|key| self.config.throttle.get(key));
        let outcome = self
            .inbox
            .record_for_scope(
                &scope,
                id,
                kind,
                message,
                DeliveryFlags {
                    quiet,
                    throttled: false,
                },
                throttle,
            )
            .await?;
        let item = outcome.item;
        let flash = if outcome.changed
            && !outcome.throttled
            && !quiet
            && message.toast.is_some()
            && let Some(flashed) = flashed
        {
            flashed.flash_inbox(&item, &scope)
        } else {
            Ok(())
        };
        if outcome.changed && !outcome.throttled && self.config.broadcast_notifications {
            let mut payload = json!({ "item": &item });
            if item["id"] != id {
                payload["counts"] = self.counts_for_item(scope, &item).await?;
            }
            self.emit(
                recipient.channel(),
                "inertiaui.inbox.arrived",
                payload,
                None,
            );
        }

        if !outcome.changed || (message.push && self.push.is_some() && !outcome.throttled && !quiet)
        {
            // A once-key conflict returns the winning row, but has no delivery ID of its own.
            let Some(stored) = self.inbox.lookup(&owner, id).await? else {
                return Ok(None);
            };
            if let Some(push) = &self.push
                && stored.can_enqueue_push(id)
                && prefs.allows(config, stored.message.category.as_deref(), "push")
            {
                // enqueue deduplicates completed jobs as well as pending ones, so retrying the
                // inbox delivery can recover a failed enqueue without repeating the arrival.
                let mut payload =
                    self.push_payload(&stored.row_id, &item, push.config().icon.as_deref())?;
                payload.lang = recipient
                    .locale
                    .as_deref()
                    .map(|locale| locale.replace('_', "-"));
                push.enqueue(
                    &owner,
                    id,
                    &payload,
                    stored.message.read_delay("push").unwrap_or(0),
                )
                .await?;
            }
        }
        flash.map_err(|error| CenterError::Invalid(error.to_string()))?;
        Ok(Some(item))
    }

    async fn counts_for_item(
        &self,
        mut scope: InboxScope,
        item: &Value,
    ) -> Result<Value, CenterError> {
        if scope.context.is_some() {
            scope.context = item["context"].as_str().map(str::to_owned);
        }
        Ok(self.inbox.summary(&scope).await?)
    }

    fn push_payload(
        &self,
        id: &str,
        item: &Value,
        default_icon: Option<&str>,
    ) -> Result<PushPayload, CenterError> {
        let mut navigate = self.config.origin.clone();
        navigate.set_path(self.config.prefix.trim_end_matches('/'));
        navigate.set_query(None);
        navigate.set_fragment(None);
        navigate
            .path_segments_mut()
            .map_err(|_| CenterError::Invalid("The push origin must support URL paths".into()))?
            .pop_if_empty()
            .push(id)
            .push("open");
        let title = item["title"]
            .as_str()
            .ok_or_else(|| CenterError::Invalid("Missing stored inbox title".into()))?;
        let mut payload = PushPayload::new(id, title, navigate.as_str());
        payload.body = item["body"].as_str().map(str::to_owned);
        payload.icon = item["actor"]["avatar"]
            .as_str()
            .filter(|avatar| {
                Url::parse(avatar)
                    .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
            })
            .or(default_icon)
            .map(str::to_owned);
        payload.context = item["context"].as_str().map(str::to_owned);
        payload.timestamp = item["createdAt"]
            .as_str()
            .and_then(|created| created.parse::<Timestamp>().ok())
            .map(|created| created.as_millisecond());
        Ok(payload)
    }

    /// Decide whether an application's external transport should send, skip or defer to the digest.
    ///
    /// Set `in_inbox` when the notification was routed to an enabled inbox at dispatch.
    /// For a channel with a `message.read_delay(channel)`, deliver the inbox immediately and
    /// schedule the external job that many minutes later. Its decision uses the current read
    /// state and preferences. Immediate channels can run in either order. The first one
    /// that needs a once or replacement key claims it through the same inbox operation.
    pub async fn delivery_decision(
        &self,
        recipient: &Recipient,
        id: &str,
        kind: &str,
        message: &InboxMessage,
        channel: &str,
        in_inbox: bool,
    ) -> Result<DeliveryDecision, CenterError> {
        message.validate()?;
        if matches!(channel, "inbox" | "push") {
            return Err(CenterError::Invalid(
                "The inbox and its push are handled by deliver".into(),
            ));
        }
        let owner = recipient.owner();
        if self.thread_muted(&owner, message).await? {
            return Ok(DeliveryDecision::Disabled);
        }
        let config = &self.config.preferences;
        let category = message.category.as_deref();
        let unless_read = message.read_delay(channel).is_some();
        let has_key = message.key.is_some() || message.once.is_some();
        if unless_read || has_key {
            if let Some(stored) = self.inbox.lookup(&owner, id).await? {
                if unless_read && (stored.read || stored.superseded) {
                    return Ok(DeliveryDecision::Disabled);
                }
            } else if unless_read && in_inbox {
                // A waiting job must never recreate a retracted or rejected delivery.
                return Ok(DeliveryDecision::Disabled);
            } else if has_key {
                let prefs = self.preferences.get(&owner).await?;
                if !prefs.allows(config, category, channel) {
                    return Ok(DeliveryDecision::Disabled);
                }
                let accepted =
                    if in_inbox && !unless_read && prefs.allows(config, category, "inbox") {
                        self.deliver(recipient, id, kind, message).await?.is_some()
                    } else {
                        !self.key_conflicts(&owner, id, message).await?
                    };
                if !accepted {
                    return Ok(DeliveryDecision::Disabled);
                }
            }
        }

        let digest = DigestMessage {
            id: id.into(),
            kind: kind.into(),
            data: message.data(),
            unless_read,
            in_inbox,
        };
        Ok(self
            .digests
            .route(
                &owner,
                config,
                category,
                channel,
                Some(&digest),
                Timestamp::now(),
            )
            .await?)
    }

    // When the inbox was disabled, an existing key can still belong to a different delivery.
    // A new replacement can pass without claiming the key while inbox delivery is disabled.
    async fn key_conflicts(
        &self,
        owner: &str,
        id: &str,
        message: &InboxMessage,
    ) -> Result<bool, CenterError> {
        let Some(key) = message.key.as_ref().or(message.once.as_ref()) else {
            return Ok(false);
        };
        let once_keys = self.inbox.pool.dialect().pick(
            "json_each(history, '$.once')",
            "jsonb_array_elements_text(CAST(history AS jsonb)->'once')",
        );
        Ok(query(&format!(
            "SELECT EXISTS(SELECT 1 FROM iun_items i WHERE i.owner = ? AND i.unique_key = ?
             AND NOT EXISTS (SELECT 1 FROM iun_delivery_ids d WHERE d.item = i.pk AND d.delivery = ?)
             AND (NOT keyed OR ? IS NULL OR EXISTS(SELECT 1 FROM {once_keys} WHERE value = ?)))",
        ))
        .bind(owner)
        .bind(key)
        .bind(id)
        .bind(&message.key)
        .bind(&message.once)
        .fetch_scalar(&self.inbox.pool)
        .await?)
    }

    /// Edit the content of a personal inbox row and notify all of the recipient's sessions.
    pub async fn update(
        &self,
        recipient: &Recipient,
        id: &str,
        message: &InboxMessage,
    ) -> Result<bool, CenterError> {
        let owner = recipient.owner();
        let updated = self.inbox.update(&owner, id, message).await?;
        if updated && self.config.broadcast_changes {
            let scope = self.scope(recipient).await?;
            if let Some(item) = self.inbox.find_personal(&scope, id).await? {
                let counts = self.counts_for_item(scope, &item).await?;
                self.emit(
                    recipient.channel(),
                    "inertiaui.inbox.changed",
                    json!({ "change": { "kind": "update", "item": item }, "counts": counts }),
                    None,
                );
            }
        }
        Ok(updated)
    }

    /// Remove a personal inbox row and broadcast its committed deletion.
    pub async fn retract(&self, recipient: &Recipient, id: &str) -> Result<bool, CenterError> {
        let owner = recipient.owner();
        if !self.config.broadcast_changes {
            return Ok(self.inbox.retract(&owner, id).await?);
        }
        let scope = self.scope(recipient).await?;
        let Some(item) = self.inbox.find_personal(&scope, id).await? else {
            return Ok(false);
        };
        let deleted = self.inbox.retract(&owner, id).await?;
        if deleted {
            let counts = self.counts_for_item(scope, &item).await?;
            self.emit(
                recipient.channel(),
                "inertiaui.inbox.changed",
                json!({ "change": { "kind": "delete", "ids": [id] }, "counts": counts }),
                None,
            );
        }
        Ok(deleted)
    }

    /// Update, retract, complete (`Result(Some(...))`) or reopen (`Result(None)`) a logical
    /// key. Passing `None` applies the change to every recipient who holds the key.
    pub async fn change_by_key(
        &self,
        recipient: Option<&Recipient>,
        key: &str,
        change: KeyChange<'_>,
    ) -> Result<u64, CenterError> {
        self.change_by_key_with(recipient, key, change, |user, _| ready(Ok(Some(user))))
            .await
    }

    /// Resolve the host's channel, locale and audiences for each committed row.
    /// The callback receives the recipient identity and row context. Returning `Ok(None)`
    /// skips the broadcast for a deleted account. The return value counts all changed rows.
    /// Resolution errors are reported after attempting the remaining broadcasts. The store
    /// has already committed the changes when the resolver runs.
    pub async fn change_by_key_with<F, Fut>(
        &self,
        recipient: Option<&Recipient>,
        key: &str,
        change: KeyChange<'_>,
        resolve: F,
    ) -> Result<u64, CenterError>
    where
        F: FnMut(Recipient, Option<String>) -> Fut,
        Fut: Future<Output = Result<Option<Recipient>, CenterError>>,
    {
        let owner = recipient.map(Recipient::owner);
        let rows = self
            .inbox
            .change_by_key(owner.as_deref(), key, change)
            .await?;
        let change = match change {
            KeyChange::Update(_) => CommittedChange::Update,
            KeyChange::Result(_) => CommittedChange::Result,
            KeyChange::Retract => CommittedChange::Retract,
        };
        self.broadcast_committed(rows, recipient, change, resolve)
            .await
    }

    /// Restore notifications due at the supplied Unix time in seconds.
    pub async fn unsnooze_due(&self, at: i64) -> Result<u64, CenterError> {
        self.unsnooze_due_with(at, |user, _| ready(Ok(Some(user))))
            .await
    }

    /// Restore due notifications and resolve each recipient for its private broadcast.
    pub async fn unsnooze_due_with<F, Fut>(&self, at: i64, resolve: F) -> Result<u64, CenterError>
    where
        F: FnMut(Recipient, Option<String>) -> Fut,
        Fut: Future<Output = Result<Option<Recipient>, CenterError>>,
    {
        let rows = self.inbox.unsnooze_due_items(at).await?;
        self.broadcast_committed(rows, None, CommittedChange::Unsnooze, resolve)
            .await
    }

    async fn broadcast_committed<F, Fut>(
        &self,
        rows: Vec<ChangedItem>,
        recipient: Option<&Recipient>,
        change: CommittedChange,
        mut resolve: F,
    ) -> Result<u64, CenterError>
    where
        F: FnMut(Recipient, Option<String>) -> Fut,
        Fut: Future<Output = Result<Option<Recipient>, CenterError>>,
    {
        let count = rows.len() as u64;
        if !self.config.broadcast_changes {
            return Ok(count);
        }
        let mut first_error = None;
        for row in rows {
            // All rows have committed. Continue broadcasting to other recipients if one host lookup fails.
            let result = async {
                let identity = match recipient {
                    Some(user) => user.clone(),
                    None => Recipient::from_owner(&row.owner)?,
                };
                let Some(user) = resolve(identity, row.context.clone()).await? else {
                    return Ok(());
                };
                if user.owner() != row.owner {
                    return Err(CenterError::Invalid(
                        "Resolved recipient does not own the changed notification".into(),
                    ));
                }
                let scope = self.scope(&user).await?;
                let payload = change.payload(&row, &scope)?;
                let counts = self.counts_for_item(scope, &row.item).await?;
                self.emit(
                    user.channel(),
                    "inertiaui.inbox.changed",
                    json!({ "change": payload, "counts": counts }),
                    None,
                );
                Ok(())
            }
            .await;
            if let Err(error) = result {
                first_error.get_or_insert(error);
            }
        }
        first_error.map_or(Ok(count), Err)
    }

    /// Publish once for the audience. Subscribers fetch the content through their own inbox scope.
    pub async fn publish_announcement(
        &self,
        announcement: &Announcement,
    ) -> Result<String, CenterError> {
        let id = announcement.publish(&self.inbox).await?;
        if self.config.broadcast_announcements {
            self.emit(
                ANNOUNCEMENTS_CHANNEL.to_owned(),
                "inertiaui.announcement.published",
                json!({ "id": id, "context": announcement.message.context }),
                None,
            );
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Dialect, query};
    use crate::push::{
        PushConfig, PushFuture, PushRequest, PushResponse, PushService, PushTransport,
        SubscribeRequest, SubscriptionKeys, Vapid,
    };
    use crate::{Broadcast, Throttle, inbox::Mutation, preferences::Category};
    use std::sync::{Arc, mpsc};

    /// Make each `event` on `table` fail until `allow` drops the trigger.
    async fn reject(center: &NotificationCenter, event: &str, table: &str) {
        let pool = &center.inbox.pool;
        if pool.dialect() == Dialect::Sqlite {
            query(&format!(
                "CREATE TRIGGER reject BEFORE {event} ON {table} BEGIN SELECT RAISE(ABORT,'rejected'); END"
            ))
            .execute(pool)
            .await
            .unwrap();
        } else {
            query("CREATE OR REPLACE FUNCTION reject() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'rejected'; END $$")
                .execute(pool)
                .await
                .unwrap();
            query(&format!(
                "CREATE TRIGGER reject BEFORE {event} ON {table} FOR EACH ROW EXECUTE FUNCTION reject()"
            ))
            .execute(pool)
            .await
            .unwrap();
        }
    }

    async fn allow(center: &NotificationCenter, table: &str) {
        let pool = &center.inbox.pool;
        let on = pool.dialect().pick(String::new(), format!(" ON {table}"));
        query(&format!("DROP TRIGGER reject{on}"))
            .execute(pool)
            .await
            .unwrap();
    }

    async fn center() -> (NotificationCenter, Recipient, mpsc::Receiver<Broadcast>) {
        let (sender, events) = mpsc::channel();
        let mut center = NotificationCenter::new(crate::db::test_pool().await)
            .with_broadcaster(move |event| sender.send(event).unwrap());
        center.config.broadcast_notifications = true;
        center.config.broadcast_changes = true;
        center.config.broadcast_announcements = true;
        center.config.preferences.pause_enabled = true;
        center.config.preferences.categories.insert(
            "comments".into(),
            Category {
                digest: true,
                ..Default::default()
            },
        );
        center.config.preferences.categories.insert(
            "security".into(),
            Category {
                locked: true,
                ..Default::default()
            },
        );
        center.migrate().await.unwrap();
        (center, Recipient::new("User", 42), events)
    }

    async fn preferences(center: &NotificationCenter, user: &Recipient, choices: Value) {
        center
            .preferences
            .update(
                &user.owner(),
                &center.config.preferences,
                serde_json::from_value(choices).unwrap(),
                Timestamp::now(),
            )
            .await
            .unwrap();
    }

    async fn mail(
        center: &NotificationCenter,
        user: &Recipient,
        id: &str,
        message: &InboxMessage,
        in_inbox: bool,
    ) -> DeliveryDecision {
        center
            .delivery_decision(user, id, "comment", message, "mail", in_inbox)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn muted_threads_mentions_locked_categories_and_preferences_apply_to_each_channel() {
        let (mut center, user, events) = center().await;
        let comment = InboxMessage::new("Reply")
            .category("comments")
            .group("topic");
        center
            .inbox
            .set_muted(&user.owner(), "topic", true)
            .await
            .unwrap();
        assert!(
            center
                .deliver(&user, "a", "comment", &comment)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            mail(&center, &user, "a", &comment, false).await,
            DeliveryDecision::Disabled
        );
        assert!(events.try_recv().is_err());

        let mention = comment.clone().mention();
        let security = comment.clone().category("security");
        preferences(&center, &user, json!({"channels":{"mail":false}})).await;
        for (id, message, decision) in [
            ("b", &mention, DeliveryDecision::Disabled),
            ("c", &security, DeliveryDecision::Send),
        ] {
            let item = center
                .deliver(&user, id, "comment", message)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(item["muted"], true);
            assert_eq!(mail(&center, &user, id, message, true).await, decision);
            assert_eq!(events.try_recv().unwrap().payload["item"], item);
        }
        center.config.actions.retain(|action| action != "mute");
        let item = center
            .deliver(&user, "d", "comment", &comment)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(item["muted"], false);
        preferences(&center, &user, json!({"preferences":{"comments":{"inbox":false,"mail":true}},"channels":{"mail":true}})).await;
        assert!(
            center
                .deliver(&user, "e", "comment", &mention)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            mail(&center, &user, "e", &mention, false).await,
            DeliveryDecision::Send
        );
    }

    #[tokio::test]
    async fn once_replacements_and_throttle_charge_only_accepted_deliveries() {
        let (mut center, user, events) = center().await;
        center.config.throttle.insert(
            "comments".into(),
            Throttle {
                limit: 2,
                seconds: 600,
            },
        );
        let first = InboxMessage::new("Started")
            .category("comments")
            .key("task")
            .once("start");
        let second = InboxMessage::new("Ready")
            .category("comments")
            .key("task")
            .once("ready");
        let (a, b) = tokio::join!(
            center.deliver(&user, "start", "task", &first),
            center.deliver(&user, "retry", "task", &first),
        );
        let accepted: Vec<_> = [a.unwrap(), b.unwrap()].into_iter().flatten().collect();
        assert_eq!(accepted.len(), 1);
        let id = accepted[0]["id"].as_str().unwrap();
        let loser = if id == "start" { "retry" } else { "start" };
        let arrival = events.try_recv().unwrap();
        assert_eq!(arrival.event, "inertiaui.inbox.arrived");
        assert!(arrival.payload.get("counts").is_none());
        assert_eq!(
            mail(&center, &user, loser, &first, true).await,
            DeliveryDecision::Disabled
        );
        assert!(
            center
                .deliver(&user, id, "task", &first)
                .await
                .unwrap()
                .is_some()
        );
        assert!(events.try_recv().is_err());

        let item = center
            .deliver(&user, "finish", "task", &second)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(item["id"], id);
        let change = events.try_recv().unwrap();
        assert_eq!(change.payload["counts"]["unread"], 1);
        assert_eq!(change.payload["item"]["title"], "Ready");
        assert_eq!(
            mail(&center, &user, "finish", &second, true).await,
            DeliveryDecision::Send
        );
        center
            .deliver(
                &user,
                "more",
                "task",
                &InboxMessage::new("More").category("comments"),
            )
            .await
            .unwrap()
            .unwrap();
        assert!(
            center
                .inbox
                .lookup(&user.owner(), "more")
                .await
                .unwrap()
                .unwrap()
                .throttled
        );
        assert!(events.try_recv().is_err());

        preferences(
            &center,
            &user,
            json!({"preferences":{"comments":{"inbox":false}}}),
        )
        .await;
        assert_eq!(
            mail(&center, &user, "later", &first, false).await,
            DeliveryDecision::Disabled
        );
        let new_stage = second.clone().once("shipped");
        assert_eq!(
            mail(&center, &user, "shipped", &new_stage, false).await,
            DeliveryDecision::Send
        );
    }

    #[tokio::test]
    async fn an_immediate_external_channel_can_win_the_key_before_the_inbox_runs() {
        let (center, user, events) = center().await;
        let message = InboxMessage::new("Export finished")
            .category("comments")
            .once("export");
        preferences(&center, &user, json!({"channels":{"mail":false}})).await;
        assert_eq!(
            mail(&center, &user, "disabled", &message, true).await,
            DeliveryDecision::Disabled
        );
        assert!(
            center
                .inbox
                .lookup(&user.owner(), "disabled")
                .await
                .unwrap()
                .is_none()
        );
        preferences(&center, &user, json!({"channels":{"mail":true}})).await;
        assert_eq!(
            mail(&center, &user, "winner", &message, true).await,
            DeliveryDecision::Send
        );
        assert_eq!(events.try_recv().unwrap().payload["item"]["id"], "winner");
        assert!(
            center
                .deliver(&user, "winner", "comment", &message)
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(
            mail(&center, &user, "other", &message, true).await,
            DeliveryDecision::Disabled
        );
        assert!(
            center
                .deliver(&user, "other", "comment", &message)
                .await
                .unwrap()
                .is_none()
        );
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn delayed_mail_checks_the_original_inbox_expectation_before_holding_a_digest() {
        let (center, user, _events) = center().await;
        let scope = center.scope(&user).await.unwrap();
        let mut message = InboxMessage::new("Activity by :name")
            .category("comments")
            .key("activity")
            .unless_read_within(10, vec!["mail".into()])
            .unwrap();
        message.title_replace.insert("name".into(), json!("Rosa"));
        assert_eq!(message.read_delay("mail"), Some(10));
        assert_eq!(message.read_delay("sms"), None);
        center
            .deliver(&user, "first", "comment", &message)
            .await
            .unwrap();
        center
            .inbox
            .mutate(&scope, "first", Mutation::Archive)
            .await
            .unwrap();
        assert_eq!(
            mail(&center, &user, "first", &message, true).await,
            DeliveryDecision::Send
        );
        center
            .inbox
            .mutate(&scope, "first", Mutation::Read)
            .await
            .unwrap();
        assert_eq!(
            mail(&center, &user, "first", &message, true).await,
            DeliveryDecision::Disabled
        );
        center
            .deliver(&user, "second", "comment", &message)
            .await
            .unwrap();
        assert_eq!(
            mail(&center, &user, "first", &message, true).await,
            DeliveryDecision::Disabled
        );
        preferences(&center, &user, json!({"frequencies":{"comments":"hourly"}})).await;
        assert_eq!(
            mail(&center, &user, "second", &message, true).await,
            DeliveryDecision::Held
        );
        assert_eq!(
            mail(&center, &user, "second", &message, true).await,
            DeliveryDecision::Held
        );
        let row = query(
            "SELECT data,unless_read,in_inbox FROM inertia_notification_digests WHERE notification_id='second'"
        ).fetch_one(&center.inbox.pool).await.unwrap();
        let data: String = row.try_get("data").unwrap();
        let unless_read: bool = row.try_get("unless_read").unwrap();
        let in_inbox: bool = row.try_get("in_inbox").unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&data).unwrap(),
            message.data()
        );
        assert!(unless_read && in_inbox);

        assert!(center.retract(&user, "first").await.unwrap());
        preferences(
            &center,
            &user,
            json!({"preferences":{"comments":{"inbox":false}}}),
        )
        .await;
        assert_eq!(
            mail(&center, &user, "second", &message, true).await,
            DeliveryDecision::Disabled
        );
        assert_eq!(
            mail(&center, &user, "mail-only", &message, false).await,
            DeliveryDecision::Held
        );
        let due = Timestamp::from_second(Timestamp::now().as_second() + 7200).unwrap();
        let report = center.digests.send_due(&center.config.preferences, &center.inbox, due, |batch| {
            assert_eq!(batch.items.len(), 1);
            assert_eq!(batch.items[0].id, "mail-only");
            assert_eq!(batch.items[0].data, json!({
                "title": "Activity by :name", "translate": {"title": {"name": "Rosa"}, "body": {}}
            }));
            ready(Ok(()))
        }).await.unwrap();
        assert_eq!(report.recipients_sent, 1);
        assert!(
            center
                .inbox
                .lookup(&user.owner(), "second")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn changes_use_committed_localized_content_and_announcements_only_broadcast_identifiers()
    {
        let (mut center, mut user, events) = center().await;
        user.translate = Arc::new(|key| {
            match key {
                "created" => "Aangemaakt",
                "edited" => "Bijgewerkt",
                _ => key,
            }
            .to_owned()
        });
        user.context = Some("team-b".into());
        let initial = InboxMessage::new("created").context("team-a");
        let item = center
            .deliver(&user, "n", "message", &initial)
            .await
            .unwrap()
            .unwrap();
        let event = events.try_recv().unwrap();
        assert_eq!(event.channel, user.channel());
        assert_eq!(item["title"], "Aangemaakt");
        assert_eq!(event.payload["item"], item);
        center
            .inbox
            .mutate(&center.scope(&user).await.unwrap(), "n", Mutation::Read)
            .await
            .unwrap();
        let edited = InboxMessage::new("edited").context("another");
        let other_user = Recipient::new("User", 99);
        assert!(!center.update(&other_user, "n", &edited).await.unwrap());
        assert!(!center.retract(&other_user, "n").await.unwrap());
        assert!(center.update(&user, "n", &edited).await.unwrap());
        let event = events.try_recv().unwrap();
        assert_eq!(event.event, "inertiaui.inbox.changed");
        assert!(event.except_socket.is_none());
        assert_eq!(event.payload["change"]["kind"], "update");
        assert_eq!(event.payload["change"]["item"]["title"], "Bijgewerkt");
        assert_eq!(event.payload["change"]["item"]["context"], "team-a");
        assert!(event.payload["change"]["item"]["readAt"].is_string());
        assert_eq!(event.payload["counts"]["context"], "team-a");
        reject(&center, "DELETE", "iun_items").await;
        assert!(center.retract(&user, "n").await.is_err());
        assert!(events.try_recv().is_err());
        allow(&center, "iun_items").await;
        assert!(center.retract(&user, "n").await.unwrap());
        let event = events.try_recv().unwrap();
        assert_eq!(
            event.payload["change"],
            json!({"kind":"delete","ids":["n"]})
        );
        assert_eq!(event.payload["counts"]["latestIds"], json!([]));
        assert!(!center.retract(&user, "n").await.unwrap());

        let announcement =
            Announcement::new(InboxMessage::new("Private plans").context("team-b")).audience("pro");
        let id = center.publish_announcement(&announcement).await.unwrap();
        let event = events.try_recv().unwrap();
        assert_eq!(event.channel, ANNOUNCEMENTS_CHANNEL);
        assert_eq!(event.event, "inertiaui.announcement.published");
        assert_eq!(event.payload, json!({"id":id, "context":"team-b"}));
        center.config.broadcast_announcements = false;
        center.publish_announcement(&announcement).await.unwrap();
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn request_delivery_flashes_only_new_alerts_for_the_authenticated_owner() {
        let (mut center, mut user, _events) = center().await;
        user.translate = Arc::new(|key| {
            match key {
                "ready" => "Klaar",
                "View" => "Bekijken",
                _ => key,
            }
            .to_owned()
        });
        let queue = FlashedToasts::from_flash(Default::default(), &json!({}));
        let mut request = http::Extensions::new();
        request.insert(queue.clone());
        let message = InboxMessage::new("ready")
            .category("comments")
            .key("task")
            .toast("success")
            .url("/task");
        center
            .deliver_in_request(&user, "first", "task", &message, &request)
            .await
            .unwrap();
        request.insert(Recipient::new("Team", &user.id));
        center
            .deliver_in_request(&user, "second", "task", &message, &request)
            .await
            .unwrap();
        assert!(queue.get().is_empty());

        request.insert(user.clone());
        center
            .deliver_in_request(&user, "accepted", "task", &message, &request)
            .await
            .unwrap();
        let flashes = queue.get();
        assert_eq!(flashes.len(), 1);
        assert_eq!(flashes[0]["id"], "inertiaui-inbox-first");
        assert_eq!(flashes[0]["title"], "Klaar");
        assert_eq!(flashes[0]["actions"][0]["label"], "Bekijken");
        center
            .deliver_in_request(&user, "accepted", "task", &message, &request)
            .await
            .unwrap();
        let now = Timestamp::now();
        center
            .preferences
            .pause(
                &user.owner(),
                &center.config.preferences,
                Timestamp::from_second(now.as_second() + 3600).unwrap(),
                now,
            )
            .await
            .unwrap();
        center
            .deliver_in_request(&user, "quiet", "task", &message, &request)
            .await
            .unwrap();
        center
            .preferences
            .resume(&user.owner(), &center.config.preferences, now)
            .await
            .unwrap();
        center.config.throttle.insert(
            "comments".into(),
            Throttle {
                limit: 0,
                seconds: 600,
            },
        );
        center
            .deliver_in_request(&user, "throttled", "task", &message, &request)
            .await
            .unwrap();
        assert_eq!(queue.get(), flashes);
    }

    #[tokio::test]
    async fn bulk_key_changes_are_committed_and_localized_for_each_owner() {
        let (mut center, user, events) = center().await;
        center.config.broadcast_notifications = false;
        let other = Recipient::new("Admin", &user.id);
        let message = InboxMessage::new("Invite").key("invite").context("acme");
        for recipient in [&user, &other] {
            center
                .deliver(recipient, "shared-id", "invite", &message)
                .await
                .unwrap();
        }
        let resolve = |mut recipient: Recipient, context: Option<String>| async move {
            recipient.broadcast_channel = Some(format!("private.{}", recipient.kind));
            let kind = recipient.kind.clone();
            recipient.translate = Arc::new(move |key| format!("{kind} {key}"));
            recipient.context = context;
            Ok(Some(recipient))
        };
        let edited = InboxMessage::new("Updated");
        let update = KeyChange::Update(&edited);
        assert_eq!(
            center
                .change_by_key_with(None, "invite", update, resolve)
                .await
                .unwrap(),
            2
        );
        let mut channels = Vec::new();
        for event in events.try_iter() {
            let kind = event.channel.strip_prefix("private.").unwrap();
            assert_eq!(event.payload["change"]["kind"], "update");
            assert_eq!(
                event.payload["change"]["item"]["title"],
                format!("{kind} Updated")
            );
            assert_eq!(event.payload["counts"]["context"], "acme");
            assert_eq!(event.payload["counts"]["unread"], 1);
            channels.push(event.channel);
        }
        channels.sort();
        assert_eq!(channels, ["private.Admin", "private.User"]);

        let replacements = [("name".into(), json!("Jo"))].into_iter().collect();
        let complete = KeyChange::Result(Some(("signed by :name", &replacements)));
        assert_eq!(
            center
                .change_by_key_with(None, "invite", complete, resolve)
                .await
                .unwrap(),
            2
        );
        for _ in 0..2 {
            let event = events.try_recv().unwrap();
            let kind = event.channel.strip_prefix("private.").unwrap();
            let change = &event.payload["change"];
            assert_eq!(change["result"], format!("{kind} signed by Jo"));
            assert_eq!(change["kind"], "item");
            assert!(change.get("item").is_none());
            assert!(event.except_socket.is_none());
        }
        assert_eq!(
            center
                .change_by_key(Some(&other), "invite", KeyChange::Result(None))
                .await
                .unwrap(),
            1
        );
        let event = events.try_recv().unwrap();
        assert_eq!(event.channel, other.channel());
        assert!(event.payload["change"]["result"].is_null());

        reject(&center, "DELETE", "iun_items").await;
        assert!(
            center
                .change_by_key(None, "invite", KeyChange::Retract)
                .await
                .is_err()
        );
        assert!(events.try_recv().is_err());
        allow(&center, "iun_items").await;
        assert_eq!(
            center
                .change_by_key(None, "invite", KeyChange::Retract)
                .await
                .unwrap(),
            2
        );
        let mut owners = Vec::new();
        for event in events.try_iter() {
            assert_eq!(
                event.payload["change"],
                json!({ "kind": "delete", "ids": ["shared-id"] })
            );
            assert_eq!(event.payload["counts"]["unread"], 0);
            owners.push(event.channel);
        }
        owners.sort();
        assert_eq!(owners, [other.channel(), user.channel()]);
    }

    #[tokio::test]
    async fn unsnooze_broadcasts_the_restored_item_once_and_checks_the_resolved_identity() {
        let (mut center, user, events) = center().await;
        center.config.broadcast_notifications = false;
        let another = Recipient::new("User", "different");
        let message = InboxMessage::new("Back");
        let now = Timestamp::now().as_second();
        let due = now + 60;
        for recipient in [&user, &another] {
            center
                .deliver(recipient, "n", "reminder", &message)
                .await
                .unwrap();
            let scope = center.scope(recipient).await.unwrap();
            center
                .inbox
                .mutate(&scope, "n", Mutation::Read)
                .await
                .unwrap();
            center
                .inbox
                .mutate(&scope, "n", Mutation::Snooze(due))
                .await
                .unwrap();
        }
        assert_eq!(center.unsnooze_due(now).await.unwrap(), 0);
        let result = center
            .unsnooze_due_with(due, |mut recipient, _| {
                if recipient.id == user.id {
                    recipient = another.clone();
                } else {
                    recipient.translate = Arc::new(|_| "Terug".into());
                }
                ready(Ok(Some(recipient)))
            })
            .await;
        assert!(matches!(result, Err(CenterError::Invalid(_))));
        let event = events.try_recv().unwrap();
        assert_eq!(event.channel, another.channel());
        let change = &event.payload["change"];
        assert_eq!(change["kind"], "item");
        assert_eq!(change["id"], "n");
        assert!(change["readAt"].is_null() && change["snoozedUntil"].is_null());
        assert_eq!(change["item"]["title"], "Terug");
        assert_eq!(event.payload["counts"]["unread"], 1);
        assert_eq!(center.unsnooze_due(due).await.unwrap(), 0);
        assert!(events.try_recv().is_err());
    }

    struct LocalPush;
    impl PushTransport for LocalPush {
        fn post(&self, _: PushRequest) -> PushFuture<'_> {
            Box::pin(async {
                Ok(PushResponse {
                    status: 201,
                    reason: None,
                })
            })
        }
    }

    #[tokio::test]
    async fn replay_recovers_a_failed_push_enqueue_with_the_stored_flags_and_translated_row() {
        let (mut center, mut user, events) = center().await;
        user.locale = Some("nl_NL".into());
        user.translate = Arc::new(|key| {
            match key {
                "ready" => "Klaar",
                "details" => "Bestanden",
                _ => key,
            }
            .to_owned()
        });
        center.config.origin = Url::parse("https://example.test/").unwrap();
        center.config.prefix = "/alerts".into();
        center.config.preferences.push_enabled = true;
        let (public, private) = Vapid::generate_keys().unwrap();
        let config = PushConfig::new(&public, &private, "mailto:push@example.test").unwrap();
        let push =
            PushService::with_transport(center.inbox.pool.clone(), config, Arc::new(LocalPush));
        push.migrate().await.unwrap();
        let device = SubscribeRequest {
            endpoint: "https://fcm.googleapis.com/local-test".into(),
            expiration_time: None,
            refresh: false,
            keys: SubscriptionKeys {
                p256dh: public,
                auth: "AAAAAAAAAAAAAAAAAAAAAA".into(),
            },
        };
        push.subscribe(&user.owner(), None, device, None)
            .await
            .unwrap();
        center.push = Some(push);
        let message = InboxMessage::new("ready")
            .body("details")
            .context("team")
            .category("comments")
            .push()
            .unless_read_within(5, vec!["push".into()])
            .unwrap();
        let id = "part/1 #";
        reject(&center, "INSERT", "inertiaui_push_jobs").await;
        assert!(matches!(
            center.deliver(&user, id, "report", &message).await,
            Err(CenterError::Push(_))
        ));
        assert_eq!(events.try_recv().unwrap().payload["item"]["title"], "Klaar");
        allow(&center, "inertiaui_push_jobs").await;
        let now = Timestamp::now();
        let until = Timestamp::from_second(now.as_second() + 3600).unwrap();
        center
            .preferences
            .pause(&user.owner(), &center.config.preferences, until, now)
            .await
            .unwrap();
        center
            .deliver(&user, id, "report", &message)
            .await
            .unwrap()
            .unwrap();
        let job = query("SELECT payload,due_at FROM inertiaui_push_jobs WHERE delivery_id=?")
            .bind(id)
            .fetch_one(&center.inbox.pool)
            .await
            .unwrap();
        let (payload, due): (String, i64) = (
            job.try_get("payload").unwrap(),
            job.try_get("due_at").unwrap(),
        );
        let payload: PushPayload = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload.id, id);
        assert_eq!(payload.title, "Klaar");
        assert_eq!(payload.body.as_deref(), Some("Bestanden"));
        assert_eq!(payload.lang.as_deref(), Some("nl-NL"));
        assert_eq!(payload.context.as_deref(), Some("team"));
        assert_eq!(
            payload.navigate,
            "https://example.test/alerts/part%2F1%20%23/open"
        );
        assert!(payload.timestamp.is_some());
        assert!(due >= now.as_second() + 300);
        assert!(events.try_recv().is_err());

        query("UPDATE inertiaui_push_jobs SET due_at=0 WHERE delivery_id=?")
            .bind(id)
            .execute(&center.inbox.pool)
            .await
            .unwrap();
        let push = center.push.as_ref().unwrap();
        assert_eq!(push.deliver_due(&center.inbox, 1).await.unwrap().len(), 1);
        center
            .deliver(&user, id, "report", &message)
            .await
            .unwrap()
            .unwrap();
        let pending: i64 = query(
            "SELECT COUNT(*) FROM inertiaui_push_jobs WHERE delivery_id=? AND payload IS NOT NULL",
        )
        .bind(id)
        .fetch_scalar(&center.inbox.pool)
        .await
        .unwrap();
        assert_eq!(pending, 0);
        assert!(push.deliver_due(&center.inbox, 1).await.unwrap().is_empty());

        let quiet = center
            .deliver(&user, "quiet", "report", &message)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(quiet["quiet"], true);
        assert_eq!(events.try_recv().unwrap().payload["item"], quiet);
        center
            .preferences
            .resume(&user.owner(), &center.config.preferences, Timestamp::now())
            .await
            .unwrap();
        center
            .deliver(&user, "quiet", "report", &message)
            .await
            .unwrap();
        let queued: i64 =
            query("SELECT COUNT(*) FROM inertiaui_push_jobs WHERE delivery_id='quiet'")
                .fetch_scalar(&center.inbox.pool)
                .await
                .unwrap();
        assert_eq!(queued, 0);
    }
}
