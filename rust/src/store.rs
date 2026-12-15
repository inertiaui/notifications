//! The inbox store: personal notifications, announcements, per-recipient state, thread mutes and
//! category throttles, on a Laravel database connection.
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use jiff::Timestamp;
use laravel::db::{self, Builder, Condition, Driver, Expr, IntoExpr, col, values};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::inbox::{
    DeliveryFlags, History, InboxCounts, InboxMessage, InboxPage, InboxScope, Item, ItemState,
    ListOptions, Mutation, RecordOutcome, StoredDelivery, invalid, iso, revision,
};

/// A personal row as it was committed (or immediately before a retraction).
#[derive(Debug)]
pub struct ChangedItem {
    /// The recipient's owner key.
    pub owner: String,
    /// The row's public ID, the first delivery ID stored in it.
    pub id: String,
    /// The row's team or tenant context, or `None`.
    pub context: Option<String>,
    /// The row serialized untranslated, with mute enabled. Use `localized` for the recipient's
    /// locale and settings.
    pub item: Value,
    revision: i64,
    row: Item,
}

impl ChangedItem {
    fn new(owner: String, row: Item) -> laravel::Result<Self> {
        let revision = revision();
        Ok(Self {
            id: row.id.clone(),
            context: row.context.clone(),
            item: row.serialize(&InboxScope::new(&owner), revision)?,
            owner,
            revision,
            row,
        })
    }

    /// The caller can resolve the recipient's locale and mute settings after the transaction.
    pub fn localized(&self, scope: &InboxScope) -> laravel::Result<Value> {
        if scope.owner != self.owner {
            return Err(invalid("inbox owner mismatch"));
        }
        self.row.serialize(scope, self.revision)
    }
}

pub(crate) struct ReadNotification {
    pub url: Option<String>,
    pub change: Option<Value>,
}

impl Item {
    fn state_change(&self, scope: &InboxScope) -> laravel::Result<Value> {
        let item = self.serialize(scope, revision())?;
        Ok(json!({
            "kind": "item", "id": self.id, "readAt": item["readAt"], "seenAt": item["seenAt"],
            "archivedAt": item["archivedAt"], "snoozedUntil": item["snoozedUntil"], "result": item["result"],
        }))
    }
}

/// Administrative changes applied to the latest row of a logical key.
#[derive(Clone, Copy, Debug)]
pub enum KeyChange<'a> {
    /// Replace the title, body, icon, image, URL, actions, actor, toast type and `with` data.
    /// State, order, category, group and context stay.
    Update(&'a InboxMessage),
    /// Save a result label and its replacements, or clear the result with `None` to bring the
    /// action buttons back.
    Result(Option<(&'a str, &'a serde_json::Map<String, Value>)>),
    /// Delete the row.
    Retract,
}

/// Durable inbox, shared announcements, per-reader state and thread mutes, on the application's
/// default database connection or the one that
/// [`CenterConfig::connection`](crate::CenterConfig::connection) names.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct InboxStore {}

#[derive(Serialize, Deserialize)]
struct Cursor {
    created: i64,
    id: String,
    #[serde(default)]
    previous: bool,
}
impl Cursor {
    fn from_row(row: &Item, previous: bool) -> laravel::Result<String> {
        Ok(URL_SAFE_NO_PAD.encode(serde_json::to_string(&Self {
            created: row.created,
            id: row.id.clone(),
            previous,
        })?))
    }
}

fn now() -> i64 {
    Timestamp::now().as_second()
}

/// Bind a value as JSON, or write SQL `null`, which every database accepts in a JSON column.
pub(crate) fn json_or_null(value: Option<impl Serialize>) -> Expr {
    match value {
        Some(value) => db::Value::json(value).into_expr(),
        None => None::<Expr>.into_expr(),
    }
}

/// An inbox row with its reader's state, as the queries of [`InboxStore::rows`] and `visible`
/// select it.
#[derive(db::FromRow)]
struct ItemRow {
    pk: i64,
    id: String,
    owner: Option<String>,
    kind: String,
    category: Option<String>,
    group_key: Option<String>,
    context: Option<String>,
    #[db(json)]
    message: InboxMessage,
    #[db(json)]
    history: History,
    collapses_until: Option<i64>,
    keyed: bool,
    quiet: bool,
    throttled: bool,
    created: i64,
    expires: Option<i64>,
    read_at: Option<i64>,
    seen_at: Option<i64>,
    archived_at: Option<i64>,
    snoozed_until: Option<i64>,
    #[db(json)]
    result: Option<Value>,
    muted: i64,
}

impl ItemRow {
    fn into_item(self) -> (Option<String>, Item) {
        let item = Item {
            pk: self.pk,
            id: self.id,
            kind: self.kind,
            category: self.category,
            group: self.group_key,
            context: self.context,
            message: self.message,
            history: self.history,
            collapsed: self.collapses_until.is_some(),
            keyed: self.keyed,
            announcement: self.owner.is_none(),
            muted: self.muted != 0,
            flags: DeliveryFlags {
                quiet: self.quiet,
                throttled: self.throttled,
            },
            created: self.created,
            expires: self.expires,
            state: ItemState {
                read: self.read_at,
                seen: self.seen_at,
                archived: self.archived_at,
                snoozed: self.snoozed_until,
                result: self.result,
            },
        };
        (self.owner, item)
    }
}

/// A row's message, for edits that keep everything else.
#[derive(db::FromRow)]
struct Content {
    pk: i64,
    #[db(json)]
    message: InboxMessage,
}

fn item(row: ItemRow) -> Item {
    row.into_item().1
}

/// The columns a recipient's counts and bulk changes read, or whole rows.
#[derive(Clone, Copy)]
enum Projection {
    Item,
    State,
}

/// The counts query's row: a category's unread and unseen counts, or one of the newest items.
#[derive(db::FromRow)]
struct CountRow {
    category: Option<String>,
    unread: i64,
    unseen: i64,
    id: Option<String>,
    created: Option<i64>,
}

fn active(at: i64) -> Condition {
    col("archived_at").is_null() & (col("snoozed_until").is_null() | col("snoozed_until").le(at))
}

/// The custom tab's data value at `field` of the message's `with` data, compared in JSON type
/// too: a JSON `true` doesn't match the number `1`.
fn tab_data(driver: Driver, field: &String, value: &Value) -> laravel::Result<Condition> {
    Ok(match driver {
        Driver::Sqlite => {
            let encoded = serde_json::to_string(value)?;
            db::raw!(
                "exists (select 1 from json_each(message, '$.meta') t where t.key = {field} and \
                 t.value = json_extract({encoded}, '$') and t.type = json_type({encoded}, '$'))"
            )
            .into()
        }
        _ => col(format!("message->meta->{field}")).json_contains(db::Value::json(value)),
    })
}

impl InboxStore {
    /// Create a store. The [`migrations`](crate::migrations) create its tables.
    pub fn new() -> Self {
        Self {}
    }

    /// Personal rows with their owner's state and mute, for changes that span recipients.
    fn rows(&self) -> Builder {
        crate::table("iun_items as i")
            .left_join(
                "iun_state as s",
                col("s.item").eq(col("i.pk")) & col("s.owner").eq(col("i.owner")),
            )
            .left_join(
                "iun_mutes as m",
                col("m.group_key").eq(col("i.group_key")) & col("m.owner").eq(col("i.owner")),
            )
            .select([
                "i.*",
                "s.read_at",
                "s.seen_at",
                "s.archived_at",
                "s.snoozed_until",
                "s.result",
            ])
            .add_select(
                [db::raw!("case when m.group_key is null then 0 else 1 end").alias("muted")],
            )
            .filter(!col("i.owner").is_null())
    }

    /// The items the scope may see: its personal notifications, in its context unless
    /// `across_contexts`, and the announcements of its context and audiences that it hasn't
    /// dismissed, that haven't expired and whose category it hasn't turned off.
    fn visible(
        &self,
        scope: &InboxScope,
        at: i64,
        across_contexts: bool,
        projection: Projection,
    ) -> Builder {
        let owner = scope.owner.as_str();
        let query = crate::table("iun_items as i").left_join(
            "iun_state as s",
            col("s.item").eq(col("i.pk")) & col("s.owner").eq(owner),
        );
        // Counts and bulk changes only read state, so they leave large messages and histories out.
        let query = match projection {
            Projection::Item => query
                .left_join(
                    "iun_mutes as m",
                    col("m.group_key").eq(col("i.group_key")) & col("m.owner").eq(owner),
                )
                .select(["i.*", "s.result"])
                .add_select([
                    db::raw!("case when m.group_key is null then 0 else 1 end").alias("muted")
                ]),
            Projection::State => query.select(["i.pk", "i.id", "i.category", "i.created"]),
        };
        let mut personal = col("i.owner").eq(owner);
        if !across_contexts && let Some(context) = &scope.context {
            personal &= col("i.context").is_null() | col("i.context").eq(context);
        }
        let announcement = col("i.owner").is_null()
            & col("s.dismissed_at").is_null()
            & (col("i.expires").is_null() | col("i.expires").gt(at))
            & (col("i.context").is_null() | col("i.context").eq(scope.context.as_deref()))
            & (col("i.audience").is_null() | col("i.audience").is_in(&scope.audiences))
            & (col("i.category").is_null()
                | col("i.category").is_not_in(&scope.disabled_categories));
        query
            .add_select(["s.read_at", "s.seen_at", "s.archived_at", "s.snoozed_until"])
            .filter(personal | announcement)
    }

    fn visible_items(&self, scope: &InboxScope, at: i64, across_contexts: bool) -> Builder {
        crate::table(db::sub(
            self.visible(scope, at, across_contexts, Projection::Item),
            "visible",
        ))
    }

    async fn get_item(
        &self,
        scope: &InboxScope,
        id: &str,
        at: i64,
    ) -> laravel::Result<Option<Item>> {
        Ok(self
            .visible_items(scope, at, true)
            .filter(col("id").eq(id))
            // A personal notification wins over an announcement with the same ID.
            .order_by(db::raw!("case when owner is null then 1 else 0 end"))
            .first::<ItemRow>()
            .await?
            .map(item))
    }

    /// Return the scope's [`InboxCounts`] as a JSON object.
    pub async fn summary(&self, scope: &InboxScope) -> laravel::Result<Value> {
        Ok(json!(self.counts(scope).await?))
    }

    /// Read counts using an already resolved inbox scope.
    pub async fn counts(&self, scope: &InboxScope) -> laravel::Result<InboxCounts> {
        self.counts_at(scope, now(), revision()).await
    }

    /// One statement reads the category counts and the newest items, so they agree on every
    /// database.
    async fn counts_at(
        &self,
        scope: &InboxScope,
        at: i64,
        rev: i64,
    ) -> laravel::Result<InboxCounts> {
        let visible = || {
            crate::table(db::sub(
                self.visible(scope, at, false, Projection::State),
                "visible",
            ))
        };
        let categories = visible()
            .select(["category"])
            .add_select([
                db::raw!("sum(case when read_at is null then 1 else 0 end)").alias("unread"),
                db::raw!("sum(case when seen_at is null then 1 else 0 end)").alias("unseen"),
                db::raw!("null").alias("id"),
                db::raw!("null").alias("created"),
            ])
            .filter(active(at))
            .group_by(["category"]);
        let newest = visible().select([col("created").max()]);
        let latest = visible()
            .select([
                db::raw!("null").alias("category"),
                db::raw!("0").alias("unread"),
                db::raw!("0").alias("unseen"),
            ])
            .add_select(["id", "created"])
            .filter(col("created").eq(newest));
        let rows = db::union_all([categories, latest])
            .get::<CountRow>()
            .await?;
        let mut counts = InboxCounts {
            context: scope.context.clone(),
            revision: rev,
            ..Default::default()
        };
        let mut latest = None;
        for row in rows {
            if let Some(id) = row.id {
                counts.latest_ids.push(id);
                latest = row.created;
            } else {
                let unread = u64::try_from(row.unread)?;
                counts.unread += unread;
                counts.unseen += u64::try_from(row.unseen)?;
                if unread > 0
                    && let Some(category) = row.category
                {
                    counts.categories.insert(category, unread);
                }
            }
        }
        counts.latest_ids.sort();
        counts.categories.sort_keys();
        counts.latest = latest
            .map(Timestamp::from_second)
            .transpose()
            .map_err(|e| invalid(e.to_string()))?;
        Ok(counts)
    }

    /// Return a page of the scope's items as the JSON endpoint's `items`, `nextCursor` and
    /// `counts`. Fails when `per_page` is not from 1 to 100.
    pub async fn page(&self, scope: &InboxScope, options: &ListOptions) -> laravel::Result<Value> {
        let page = self.paginate(scope, options).await?;
        Ok(json!({"items": page.items, "nextCursor": page.next_cursor, "counts": page.counts}))
    }

    /// Return a cursor page of the scope's items, with the counts read in the same transaction.
    /// Fails when `per_page` is not from 1 to 100.
    pub async fn paginate(
        &self,
        scope: &InboxScope,
        options: &ListOptions,
    ) -> laravel::Result<InboxPage> {
        if !(1..=100).contains(&options.per_page) {
            return Err(invalid("per_page must be from 1 to 100"));
        }
        let cursor: Option<Cursor> = options
            .cursor
            .as_deref()
            .and_then(|value| URL_SAFE_NO_PAD.decode(value).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let (at, rev) = (now(), revision());
        let previous = cursor.as_ref().is_some_and(|c| c.previous);
        let mut query = self.visible_items(scope, at, false);
        query = match options.filter.as_str() {
            "archived" => query.filter(!col("archived_at").is_null()),
            "snoozed" => query.filter(col("archived_at").is_null() & col("snoozed_until").gt(at)),
            "unread" => query.filter(active(at) & col("read_at").is_null()),
            _ => query.filter(active(at)),
        };
        for category in [&options.category, &options.tab_category]
            .into_iter()
            .flatten()
        {
            query = query.filter(col("category").eq(category));
        }
        let driver = crate::connection()?.driver();
        for (field, value) in &options.tab_data {
            query = query.filter(tab_data(driver, field, value)?);
        }
        if let Some(c) = &cursor {
            query = query.filter(if previous {
                col("created").gt(c.created) | (col("created").eq(c.created) & col("id").gt(&c.id))
            } else {
                col("created").lt(c.created) | (col("created").eq(c.created) & col("id").lt(&c.id))
            });
        }
        query = if previous {
            query
                .order_by(col("created").asc())
                .order_by(col("id").asc())
        } else {
            query
                .order_by(col("created").desc())
                .order_by(col("id").desc())
        };
        let query = query.limit(u64::from(options.per_page) + 1);
        let (counts, mut rows) = crate::connection()?
            .transaction(async |_| {
                let counts = self.counts_at(scope, at, rev).await?;
                Ok((counts, query.get::<ItemRow>().await?))
            })
            .await?;
        let has_more = rows.len() > options.per_page as usize;
        rows.truncate(options.per_page as usize);
        if previous {
            rows.reverse();
        }
        let rows: Vec<Item> = rows.into_iter().map(item).collect();
        let may_go_back = if previous { has_more } else { cursor.is_some() };
        let may_go_forward = if previous { true } else { has_more };
        let previous_cursor = rows
            .first()
            .filter(|_| may_go_back)
            .map(|row| Cursor::from_row(row, true))
            .transpose()?;
        let next_cursor = rows
            .last()
            .filter(|_| may_go_forward)
            .map(|row| Cursor::from_row(row, false))
            .transpose()?;
        let items = rows
            .iter()
            .map(|row| row.serialize(scope, rev))
            .collect::<laravel::Result<_>>()?;
        Ok(InboxPage {
            items,
            previous_cursor,
            next_cursor,
            current_cursor: cursor.and(options.cursor.clone()),
            counts: json!(counts),
        })
    }

    /// Return a visible notification or announcement by ID, serialized for the scope, or `None`.
    /// Unlike lists, this includes personal notifications of other contexts.
    pub async fn find(&self, scope: &InboxScope, id: &str) -> laravel::Result<Option<Value>> {
        let rev = revision();
        self.get_item(scope, id, now())
            .await?
            .map(|i| i.serialize(scope, rev))
            .transpose()
    }

    /// Store a delivery of the notification type `kind` under the delivery ID `id`, without
    /// flags or throttle. A replayed delivery ID returns the stored row unchanged.
    pub async fn record(
        &self,
        owner: &str,
        id: &str,
        kind: &str,
        message: &InboxMessage,
    ) -> laravel::Result<RecordOutcome> {
        self.record_with_flags(owner, id, kind, message, DeliveryFlags::default())
            .await
    }

    /// Store a delivery like `record`, with the given quiet and throttled flags.
    pub async fn record_with_flags(
        &self,
        owner: &str,
        id: &str,
        kind: &str,
        message: &InboxMessage,
        flags: DeliveryFlags,
    ) -> laravel::Result<RecordOutcome> {
        self.record_for_scope(&InboxScope::new(owner), id, kind, message, flags, None)
            .await
    }

    /// The fixed-window throttle is charged once per new delivery, in the same transaction as the write.
    pub async fn record_with_throttle(
        &self,
        owner: &str,
        id: &str,
        kind: &str,
        message: &InboxMessage,
        flags: DeliveryFlags,
        throttle: Option<&crate::Throttle>,
    ) -> laravel::Result<RecordOutcome> {
        self.record_for_scope(&InboxScope::new(owner), id, kind, message, flags, throttle)
            .await
    }

    /// Serialize the committed arrival in the recipient's locale, even when stored by a worker.
    pub async fn record_for_scope(
        &self,
        scope: &InboxScope,
        id: &str,
        kind: &str,
        message: &InboxMessage,
        flags: DeliveryFlags,
        throttle: Option<&crate::Throttle>,
    ) -> laravel::Result<RecordOutcome> {
        self.record_inner(
            scope,
            id,
            kind,
            message,
            flags,
            throttle.map(|t| (t.limit, t.seconds)),
            None,
        )
        .await
    }

    /// Store a past notification as sent at `sent` and read at `read`, both Unix seconds. It counts
    /// as seen at `sent`, never collapses, and returns an existing row with its ID or key unchanged.
    pub async fn import(
        &self,
        owner: &str,
        id: &str,
        kind: &str,
        message: &InboxMessage,
        sent: i64,
        read: Option<i64>,
    ) -> laravel::Result<RecordOutcome> {
        self.record_inner(
            &InboxScope::new(owner),
            id,
            kind,
            message,
            DeliveryFlags::default(),
            None,
            Some((sent, read)),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn record_inner(
        &self,
        scope: &InboxScope,
        id: &str,
        kind: &str,
        message: &InboxMessage,
        mut flags: DeliveryFlags,
        throttle: Option<(u32, u32)>,
        import: Option<(i64, Option<i64>)>,
    ) -> laravel::Result<RecordOutcome> {
        message.validate()?;
        let owner = scope.owner.as_str();
        let at = import.map_or_else(now, |s| s.0);
        let key = message.key.as_deref().or(message.once.as_deref());
        crate::write(async || {
            let mut existing: Option<String> = crate::table("iun_items as i")
                .join("iun_delivery_ids as d", col("d.item").eq(col("i.pk")))
                .filter(col("d.owner").eq(owner) & col("d.delivery").eq(id))
                .value("i.id")
                .await?;
            let already_delivered = existing.is_some();
            if existing.is_none()
                && let Some(key) = key
            {
                existing = crate::table("iun_items")
                    .filter(col("owner").eq(owner) & col("unique_key").eq(key))
                    .value("id")
                    .await?;
            }
            if existing.is_none() && import.is_none() && message.collapse_minutes.is_some() {
                existing = crate::table("iun_items as i")
                    .left_join(
                        "iun_state as s",
                        col("s.item").eq(col("i.pk")) & col("s.owner").eq(col("i.owner")),
                    )
                    .filter(
                        col("i.owner").eq(owner)
                            & col("i.context").eq(message.context.as_deref())
                            & col("i.group_key").eq(message.group.as_deref())
                            & col("i.collapses_until").gt(at)
                            & col("s.archived_at").is_null()
                            & (col("s.snoozed_until").is_null() | col("s.snoozed_until").le(at)),
                    )
                    .order_by(col("i.collapses_until").desc())
                    .order_by(col("i.pk").desc())
                    .value("i.id")
                    .await?;
            }
            let mut history = History::default();
            let mut pk = None;
            if let Some(target) = existing.as_deref() {
                let row = self
                    .get_item(scope, target, at)
                    .await?
                    .ok_or_else(|| laravel::Error::msg("the inbox row disappeared"))?;
                let replacing = message.key.is_some()
                    && row.keyed
                    && message
                        .once
                        .as_ref()
                        .is_none_or(|key| !row.history.once.contains(key));
                if already_delivered
                    || import.is_some()
                    || (!replacing && message.collapse_minutes.is_none())
                {
                    return Ok(RecordOutcome {
                        item: row.serialize(scope, revision())?,
                        changed: false,
                        throttled: row.flags.throttled,
                    });
                }
                pk = Some(row.pk);
                history = row.history;
            }
            if let (Some((limit, window)), Some(category)) = (throttle, message.category.as_deref())
            {
                let throttles = crate::table("iun_throttles")
                    .filter(col("owner").eq(owner) & col("category").eq(category));
                let (hits, expires) = match throttles
                    .select(["hits", "expires"])
                    .first::<(i64, i64)>()
                    .await?
                {
                    Some((hits, expires)) if expires > at => (hits + 1, expires),
                    _ => (1, at + i64::from(window)),
                };
                crate::table("iun_throttles")
                    .upsert(
                        values! { owner: owner, category: category, hits: hits, expires: expires },
                        ["owner", "category"],
                        ["hits", "expires"],
                    )
                    .await?;
                flags.throttled = hits > i64::from(limit);
            }
            history.add(id, message);
            let pk = if let Some(pk) = pk {
                crate::table("iun_items")
                    .filter(col("pk").eq(pk))
                    .update(values! {
                        kind: kind,
                        category: message.category.as_deref(),
                        group_key: message.group.as_deref(),
                        context: message.context.as_deref(),
                        message: db::Value::json(message),
                        history: db::Value::json(&history),
                        created: at,
                        quiet: flags.quiet,
                        throttled: flags.throttled,
                    })
                    .await?;
                let mut reset = values! {
                    read_at: None::<i64>,
                    seen_at: None::<i64>,
                    result: None::<Expr>,
                };
                // A replacement by key brings the row back to the top of the inbox.
                if message.key.is_some() {
                    reset = reset
                        .set("archived_at", None::<i64>)
                        .set("snoozed_until", None::<i64>);
                }
                crate::table("iun_state")
                    .filter(col("item").eq(pk) & col("owner").eq(owner))
                    .update(reset)
                    .await?;
                pk
            } else {
                let end = if import.is_none() {
                    message.collapse_minutes.map(|m| at + i64::from(m) * 60)
                } else {
                    None
                };
                let pk = crate::table("iun_items")
                    .insert_get_id(
                        values! {
                            id: id,
                            owner: owner,
                            kind: kind,
                            category: message.category.as_deref(),
                            group_key: message.group.as_deref(),
                            context: message.context.as_deref(),
                            unique_key: key,
                            message: db::Value::json(message),
                            history: db::Value::json(&history),
                            keyed: message.key.is_some(),
                            collapses_until: end,
                            quiet: flags.quiet,
                            throttled: flags.throttled,
                            created: at,
                        },
                        "pk",
                    )
                    .await?;
                if let Some((sent, read)) = import {
                    crate::table("iun_state")
                        .insert(values! { item: pk, owner: owner, read_at: read, seen_at: sent })
                        .await?;
                }
                pk
            };
            crate::table("iun_delivery_ids")
                .insert(values! { owner: owner, delivery: id, item: pk })
                .await?;
            let row = self
                .get_item(scope, existing.as_deref().unwrap_or(id), at)
                .await?
                .ok_or_else(|| laravel::Error::msg("the inbox row disappeared"))?;
            Ok(RecordOutcome {
                item: row.serialize(scope, revision())?,
                changed: true,
                throttled: flags.throttled,
            })
        })
        .await
    }

    /// Resolve an original delivery after it collapsed into a row or replaced one by key.
    pub async fn lookup(
        &self,
        owner: &str,
        delivery_id: &str,
    ) -> laravel::Result<Option<StoredDelivery>> {
        let Some(row) = self
            .visible_items(&InboxScope::new(owner), now(), true)
            .join("iun_delivery_ids as d", col("d.item").eq(col("visible.pk")))
            .select(["visible.*"])
            .filter(col("d.owner").eq(owner) & col("d.delivery").eq(delivery_id))
            .first::<ItemRow>()
            .await?
        else {
            return Ok(None);
        };
        let row = item(row);
        let superseded = row.keyed && row.history.ids.last().is_some_and(|id| id != delivery_id);
        let collapsed = if row.keyed {
            Some(json!({"ids": row.history.ids, "once": row.history.once}))
        } else if row.collapsed {
            Some(json!({
                "ids": row.history.ids,
                "actors": row.history.actors,
                "actor_keys": row.history.actor_keys,
            }))
        } else {
            None
        };
        Ok(Some(StoredDelivery {
            row_id: row.id,
            superseded,
            read: row.state.read.is_some(),
            archived: row.state.archived.is_some(),
            quiet: row.flags.quiet,
            throttled: row.flags.throttled,
            message: row.message,
            collapsed,
        }))
    }

    /// Return the owner's personal notification by ID, untranslated, or `None`.
    pub async fn find_notification(&self, owner: &str, id: &str) -> laravel::Result<Option<Value>> {
        self.find_personal(&InboxScope::new(owner), id).await
    }
    /// Return a personal notification by ID from any context, serialized for the scope, or
    /// `None`. Announcements are not returned.
    pub async fn find_personal(
        &self,
        scope: &InboxScope,
        id: &str,
    ) -> laravel::Result<Option<Value>> {
        self.visible_items(scope, now(), true)
            .filter(!col("owner").is_null() & col("id").eq(id))
            .first::<ItemRow>()
            .await?
            .map(|row| item(row).serialize(scope, revision()))
            .transpose()
    }

    /// Return whether the owner muted the thread of this group key.
    pub async fn muted(&self, owner: &str, group: &str) -> laravel::Result<bool> {
        crate::table("iun_mutes")
            .filter(col("owner").eq(owner) & col("group_key").eq(group))
            .exists()
            .await
    }

    /// Mute or unmute the owner's thread of this group key.
    pub async fn set_muted(&self, owner: &str, group: &str, muted: bool) -> laravel::Result<()> {
        self.write_mute(owner, group, muted).await
    }

    async fn write_mute(&self, owner: &str, group: &str, muted: bool) -> laravel::Result<()> {
        let mutes = crate::table("iun_mutes");
        if muted {
            mutes
                .insert_or_ignore(values! { owner: owner, group_key: group })
                .await?;
        } else {
            mutes
                .filter(col("owner").eq(owner) & col("group_key").eq(group))
                .delete()
                .await?;
        }
        Ok(())
    }

    pub(crate) async fn read_personal(
        &self,
        scope: &InboxScope,
        id: &str,
    ) -> laravel::Result<Option<ReadNotification>> {
        crate::write(async || {
            let at = now();
            let Some(mut item) = self.get_item(scope, id, at).await? else {
                return Ok(None);
            };
            if item.announcement {
                return Ok(None);
            }
            let change = if item.state.read.is_none() {
                self.apply(scope, &mut item, Mutation::Read, at).await?;
                Some(item.state_change(scope)?)
            } else {
                None
            };
            Ok(Some(ReadNotification {
                url: item.message.url,
                change,
            }))
        })
        .await
    }

    /// Apply a mutation to one visible item and return the change for the recipient's sessions.
    /// Returns `None` when the item is not visible, or for mute, unmute or complete on an
    /// announcement.
    pub async fn mutate(
        &self,
        scope: &InboxScope,
        id: &str,
        action: Mutation,
    ) -> laravel::Result<Option<Value>> {
        crate::write(async || {
            let at = now();
            let Some(mut target) = self.get_item(scope, id, at).await? else {
                return Ok(None);
            };
            let change = match action {
                Mutation::Mute | Mutation::Unmute => {
                    if target.announcement {
                        return Ok(None);
                    }
                    let group = target
                        .group
                        .as_deref()
                        .ok_or_else(|| invalid("the notification has no group to mute"))?;
                    let muted = action == Mutation::Mute;
                    self.write_mute(&scope.owner, group, muted).await?;
                    json!({"kind":"mute","group":group,"muted":muted})
                }
                Mutation::Delete => {
                    self.delete_one(scope, &target, at).await?;
                    json!({"kind":"delete","ids":[id]})
                }
                action => {
                    if target.announcement && matches!(action, Mutation::Complete(_)) {
                        return Ok(None);
                    }
                    self.apply(scope, &mut target, action, at).await?;
                    target.state_change(scope)?
                }
            };
            Ok(Some(change))
        })
        .await
    }

    async fn delete_one(&self, scope: &InboxScope, target: &Item, at: i64) -> laravel::Result<()> {
        if target.announcement {
            crate::table("iun_state")
                .upsert(
                    values! { item: target.pk, owner: scope.owner.as_str(), dismissed_at: at },
                    ["item", "owner"],
                    ["dismissed_at"],
                )
                .await?;
        } else {
            crate::table("iun_items")
                .filter(col("pk").eq(target.pk))
                .delete()
                .await?;
        }
        Ok(())
    }

    async fn apply(
        &self,
        scope: &InboxScope,
        target: &mut Item,
        action: Mutation,
        at: i64,
    ) -> laravel::Result<()> {
        let state = &mut target.state;
        match action {
            Mutation::Read => {
                if state.read.is_none() {
                    state.read = Some(at);
                    state.seen.get_or_insert(at);
                }
            }
            Mutation::Unread => state.read = None,
            Mutation::Seen => {
                state.seen.get_or_insert(at);
            }
            Mutation::Archive => {
                state.archived.get_or_insert(at);
            }
            Mutation::Unarchive => state.archived = None,
            Mutation::Snooze(until) => {
                iso(until)?;
                state.snoozed = Some(until);
            }
            Mutation::Unsnooze => state.snoozed = None,
            Mutation::Complete(index) => {
                let action = target
                    .message
                    .actions
                    .get(index)
                    .ok_or_else(|| invalid("invalid action index"))?;
                let label = action["result"]
                    .as_str()
                    .ok_or_else(|| invalid("the action has no result"))?;
                state.result =
                    Some(json!({"label":label,"translate":action["translate"]["result"]}));
            }
            _ => return Err(invalid("unsupported inbox state change")),
        }
        self.write_state(target.pk, &scope.owner, state).await
    }

    async fn write_state(&self, pk: i64, owner: &str, state: &ItemState) -> laravel::Result<()> {
        crate::table("iun_state")
            .upsert(
                values! {
                    item: pk,
                    owner: owner,
                    read_at: state.read,
                    seen_at: state.seen,
                    archived_at: state.archived,
                    snoozed_until: state.snoozed,
                    result: json_or_null(state.result.as_ref()),
                },
                ["item", "owner"],
                [
                    "read_at",
                    "seen_at",
                    "archived_at",
                    "snoozed_until",
                    "result",
                ],
            )
            .await?;
        Ok(())
    }

    /// Apply a mutation to the visible items with these IDs in the scope's context, and return
    /// the change listing the IDs it ran on. Mute, unmute and complete fail.
    pub async fn batch(
        &self,
        scope: &InboxScope,
        ids: &[String],
        action: Mutation,
    ) -> laravel::Result<Value> {
        if matches!(
            action,
            Mutation::Mute | Mutation::Unmute | Mutation::Complete(_)
        ) {
            return Err(invalid("unsupported batch action"));
        }
        let at = now();
        if let Mutation::Snooze(until) = action {
            iso(until)?;
        }
        let changed = crate::write(async || {
            let rows = crate::table(db::sub(
                self.visible(scope, at, false, Projection::Item),
                "visible",
            ))
            .filter(col("id").is_in(ids))
            .order_by("pk")
            .get::<ItemRow>()
            .await?;
            let mut changed = Vec::new();
            for row in rows {
                let mut item = item(row);
                if action == Mutation::Delete {
                    self.delete_one(scope, &item, at).await?;
                } else {
                    self.apply(scope, &mut item, action, at).await?;
                }
                changed.push(item.id);
            }
            Ok::<_, laravel::Error>(changed)
        })
        .await?;
        if action == Mutation::Delete {
            return Ok(json!({"kind":"delete","ids":changed}));
        }
        let mut change = json!({"kind":"items","action":action.name(),"ids":changed,"at":iso(at)?});
        if let Mutation::Snooze(until) = action {
            change["until"] = json!(iso(until)?);
        }
        Ok(change)
    }

    /// Apply `Read`, `Seen` or `Archive` to the visible items created until `before`, in Unix
    /// seconds, and return the change. With `ids`, items created at `before` itself are included
    /// only when listed. `category` limits the items, and `only_read` archives only read ones.
    /// `Read` skips archived and snoozed items. Other mutations fail.
    pub async fn bulk(
        &self,
        scope: &InboxScope,
        action: Mutation,
        before: i64,
        ids: Option<&[String]>,
        category: Option<&str>,
        only_read: bool,
    ) -> laravel::Result<Value> {
        let timestamp = iso(before)?;
        let at = now();
        let mut query = crate::table(db::sub(
            self.visible(scope, at, false, Projection::State),
            "visible",
        ))
        .select(["pk"])
        .filter(match ids {
            Some(ids) => {
                col("created").lt(before) | (col("created").eq(before) & col("id").is_in(ids))
            }
            None => col("created").le(before),
        })
        .filter(category.map(|category| col("category").eq(category)));
        let columns: &[&str] = match action {
            Mutation::Read => {
                query = query.filter(col("read_at").is_null() & active(at));
                &["read_at", "seen_at"]
            }
            Mutation::Seen => {
                query = query.filter(col("seen_at").is_null());
                &["seen_at"]
            }
            Mutation::Archive => {
                query = query
                    .filter(col("archived_at").is_null())
                    .when(only_read, |query| query.filter(!col("read_at").is_null()));
                &["archived_at"]
            }
            _ => return Err(invalid("unsupported bulk action")),
        };
        crate::write(async || {
            let pks = query.pluck::<i64>("pk").await?;
            for chunk in pks.chunks(500) {
                let rows: Vec<_> = chunk
                    .iter()
                    .map(|pk| {
                        columns.iter().fold(
                            values! { item: *pk, owner: scope.owner.as_str() },
                            |row, column| row.set(column, at),
                        )
                    })
                    .collect();
                crate::table("iun_state")
                    .upsert(rows, ["item", "owner"], columns.to_vec())
                    .await?;
            }
            Ok::<_, laravel::Error>(())
        })
        .await?;
        let mut change =
            json!({"kind":action.name(),"before":timestamp,"ids":ids,"category":category});
        if action == Mutation::Archive {
            change["onlyRead"] = json!(only_read);
        }
        Ok(change)
    }

    /// Edit content without changing an item's ordering, delivery rules or read state.
    pub async fn update(
        &self,
        owner: &str,
        id: &str,
        message: &InboxMessage,
    ) -> laravel::Result<bool> {
        self.edit_content(Some(owner), id, message, false)
            .await
            .map(|count| count != 0)
    }
    /// Edit the content of the personal notifications stored under this `key` or `once` key, for
    /// one owner or every owner, like `update`. Return how many changed.
    pub async fn update_by_key(
        &self,
        owner: Option<&str>,
        key: &str,
        message: &InboxMessage,
    ) -> laravel::Result<u64> {
        self.edit_content(owner, key, message, true).await
    }
    async fn edit_content(
        &self,
        owner: Option<&str>,
        key: &str,
        message: &InboxMessage,
        by_key: bool,
    ) -> laravel::Result<u64> {
        // Routing/delivery metadata belongs to the stored event. Replace only the content that readers see.
        crate::write(async || {
            let mut changed = 0;
            let rows = crate::table("iun_items")
                .select(["pk", "message"])
                .filter(!col("owner").is_null())
                .filter(owner.map(|owner| col("owner").eq(owner)))
                .filter(col(if by_key { "unique_key" } else { "id" }).eq(key))
                .get::<Content>()
                .await?;
            for Content {
                pk,
                message: mut content,
            } in rows
            {
                Self::replace_content(&mut content, message);
                crate::table("iun_items")
                    .filter(col("pk").eq(pk))
                    .update(values! { message: db::Value::json(&content) })
                    .await?;
                changed += 1;
            }
            Ok(changed)
        })
        .await
    }
    fn replace_content(content: &mut InboxMessage, message: &InboxMessage) {
        content.title = message.title.clone();
        content.title_replace = message.title_replace.clone();
        content.body = message.body.clone();
        content.body_replace = message.body_replace.clone();
        content.icon = message.icon.clone();
        content.image = message.image.clone();
        content.url = message.url.clone();
        content.actions = message.actions.clone();
        content.actor = message.actor.clone();
        content.toast = message.toast.clone();
        content.meta = message.meta.clone();
    }

    /// Return an authoritative snapshot for each recipient's broadcast when changing a logical key.
    pub async fn change_by_key(
        &self,
        owner: Option<&str>,
        key: &str,
        change: KeyChange<'_>,
    ) -> laravel::Result<Vec<ChangedItem>> {
        crate::write(async || {
            let rows = self
                .rows()
                .filter(owner.map(|owner| col("i.owner").eq(owner)))
                .filter(col("i.unique_key").eq(key))
                .get::<ItemRow>()
                .await?;
            let mut changed = Vec::with_capacity(rows.len());
            for row in rows {
                let (owner, mut item) = row.into_item();
                let owner = owner.unwrap_or_default();
                match change {
                    KeyChange::Update(message) => {
                        Self::replace_content(&mut item.message, message);
                        crate::table("iun_items")
                            .filter(col("pk").eq(item.pk))
                            .update(values! { message: db::Value::json(&item.message) })
                            .await?;
                    }
                    KeyChange::Result(result) => {
                        item.state.result = result.map(
                            |(label, replacements)| json!({"label": label, "translate": replacements}),
                        );
                        self.write_state(item.pk, &owner, &item.state).await?;
                    }
                    KeyChange::Retract => {
                        crate::table("iun_items")
                            .filter(col("pk").eq(item.pk))
                            .delete()
                            .await?;
                    }
                }
                changed.push(ChangedItem::new(owner, item)?);
            }
            Ok(changed)
        })
        .await
    }
    /// Delete the owner's personal notification with this ID and return whether it existed.
    pub async fn retract(&self, owner: &str, id: &str) -> laravel::Result<bool> {
        let deleted = crate::write(async || {
            crate::table("iun_items")
                .filter(col("owner").eq(owner) & col("id").eq(id))
                .delete()
                .await
        })
        .await?;
        Ok(deleted > 0)
    }
    /// Delete the personal notifications stored under this `key` or `once` key, for one owner or
    /// every owner, and return how many were deleted.
    pub async fn retract_by_key(&self, owner: Option<&str>, key: &str) -> laravel::Result<u64> {
        crate::write(async || {
            delete_items(
                crate::table("iun_items")
                    .filter(!col("owner").is_null() & col("unique_key").eq(key))
                    .filter(owner.map(|owner| col("owner").eq(owner))),
            )
            .await
        })
        .await
    }

    /// Set a translated outcome; passing None restores the action buttons.
    pub async fn set_result(
        &self,
        owner: &str,
        id: &str,
        result: Option<(&str, &serde_json::Map<String, Value>)>,
    ) -> laravel::Result<bool> {
        let rows = self
            .set_results(
                crate::table("iun_items").filter(col("owner").eq(owner) & col("id").eq(id)),
                result,
            )
            .await?;
        Ok(rows > 0)
    }

    /// Complete or revert every occurrence of a logical key, optionally for just one recipient.
    pub async fn set_result_by_key(
        &self,
        owner: Option<&str>,
        key: &str,
        result: Option<(&str, &serde_json::Map<String, Value>)>,
    ) -> laravel::Result<u64> {
        self.set_results(
            crate::table("iun_items")
                .filter(!col("owner").is_null() & col("unique_key").eq(key))
                .filter(owner.map(|owner| col("owner").eq(owner))),
            result,
        )
        .await
    }

    async fn set_results(
        &self,
        items: Builder,
        result: Option<(&str, &serde_json::Map<String, Value>)>,
    ) -> laravel::Result<u64> {
        let result =
            result.map(|(label, replacements)| json!({"label": label, "translate": replacements}));
        crate::write(async || {
            let rows = items.select(["pk", "owner"]).get::<(i64, String)>().await?;
            for (pk, owner) in &rows {
                crate::table("iun_state")
                    .upsert(
                        values! { item: *pk, owner: owner.as_str(), result: json_or_null(result.as_ref()) },
                        ["item", "owner"],
                        ["result"],
                    )
                    .await?;
            }
            Ok(rows.len() as u64)
        })
        .await
    }

    /// A due snooze moves a personal row back to the top once, at its scheduled time.
    pub async fn unsnooze_due(&self, at: i64) -> laravel::Result<u64> {
        Ok(self.unsnooze_due_items(at).await?.len() as u64)
    }

    /// Reopen due personal notifications atomically; overlapping runs return each restored row once.
    pub async fn unsnooze_due_items(&self, at: i64) -> laravel::Result<Vec<ChangedItem>> {
        crate::write(async || {
            let rows = self
                .rows()
                .filter(col("s.archived_at").is_null() & col("s.snoozed_until").le(at))
                .order_by("s.snoozed_until")
                .order_by("i.pk")
                .get::<ItemRow>()
                .await?;
            let mut changed = Vec::with_capacity(rows.len());
            for row in rows {
                let (owner, mut item) = row.into_item();
                let owner = owner.unwrap_or_default();
                item.created = item.state.snoozed.unwrap_or(item.created);
                item.state.read = None;
                item.state.seen = None;
                item.state.snoozed = None;
                crate::table("iun_items")
                    .filter(col("pk").eq(item.pk))
                    .update(values! { created: item.created })
                    .await?;
                self.write_state(item.pk, &owner, &item.state).await?;
                changed.push(ChangedItem::new(owner, item)?);
            }
            Ok(changed)
        })
        .await
    }
    /// Delete the announcements that expired by `at` and every item created before `older_than`,
    /// both Unix seconds, and return how many were deleted. `None` keeps old items.
    pub async fn prune(&self, at: i64, older_than: Option<i64>) -> laravel::Result<u64> {
        let mut expired = col("owner").is_null() & col("expires").le(at);
        if let Some(older_than) = older_than {
            expired |= col("created").lt(older_than);
        }
        crate::write(async || delete_items(crate::table("iun_items").filter(expired)).await).await
    }
}

/// Delete the items and return how many there were. On SQLite, Laravel Rust's delete count also
/// includes the rows that the foreign keys delete with each item, so this counts the items first.
/// The write transaction keeps the two queries in step.
async fn delete_items(items: Builder) -> laravel::Result<u64> {
    let count = items.count().await?;
    items.delete().await?;
    Ok(count)
}
