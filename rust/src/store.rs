//! The inbox store: personal notifications, announcements, per-recipient state, thread mutes and
//! category throttles.
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::{Conn, Dialect, Pool, Query, Row, query};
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
    fn new(owner: String, row: Item) -> Result<Self, sqlx::Error> {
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
    pub fn localized(&self, scope: &InboxScope) -> Result<Value, sqlx::Error> {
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
    fn state_change(&self, scope: &InboxScope) -> Result<Value, sqlx::Error> {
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

/// Durable inbox, shared announcements, per-reader state and thread mutes on one database pool.
#[derive(Clone, Debug)]
pub struct InboxStore {
    /// The pool that holds the inbox tables.
    pub pool: Pool,
}

const SQLITE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS iun_items (
    pk INTEGER PRIMARY KEY,
    id TEXT NOT NULL, owner TEXT, kind TEXT NOT NULL,
    category TEXT, group_key TEXT, context TEXT, unique_key TEXT,
    message TEXT NOT NULL, history TEXT NOT NULL DEFAULT '{}', keyed INTEGER NOT NULL DEFAULT 0,
    collapses_until INTEGER, quiet INTEGER NOT NULL DEFAULT 0, throttled INTEGER NOT NULL DEFAULT 0,
    created INTEGER NOT NULL, audience TEXT, expires INTEGER,
    UNIQUE (owner,id), UNIQUE(owner,unique_key)
);
CREATE UNIQUE INDEX IF NOT EXISTS iun_public_id ON iun_items(id) WHERE owner IS NULL;
CREATE INDEX IF NOT EXISTS iun_owner_time ON iun_items(owner,created DESC,id DESC);
CREATE INDEX IF NOT EXISTS iun_collapsible ON iun_items(owner,group_key,context,collapses_until DESC);
CREATE TABLE IF NOT EXISTS iun_state (
    item INTEGER NOT NULL REFERENCES iun_items(pk) ON DELETE CASCADE,
    owner TEXT NOT NULL, read INTEGER, seen INTEGER, archived INTEGER, snoozed INTEGER,
    result TEXT, dismissed INTEGER, PRIMARY KEY(item, owner)
);
CREATE TABLE IF NOT EXISTS iun_delivery_ids (
    owner TEXT NOT NULL, delivery TEXT NOT NULL, item INTEGER NOT NULL REFERENCES iun_items(pk) ON DELETE CASCADE,
    PRIMARY KEY(owner,delivery)
);
CREATE INDEX IF NOT EXISTS iun_delivery_item ON iun_delivery_ids(item);
CREATE TABLE IF NOT EXISTS iun_mutes (owner TEXT NOT NULL, group_key TEXT NOT NULL, PRIMARY KEY(owner,group_key));
CREATE TABLE IF NOT EXISTS iun_throttles (owner TEXT NOT NULL, category TEXT NOT NULL, hits INTEGER NOT NULL,
    expires INTEGER NOT NULL, PRIMARY KEY(owner,category));
CREATE TRIGGER IF NOT EXISTS iun_item_cleanup AFTER DELETE ON iun_items BEGIN
    DELETE FROM iun_state WHERE item=OLD.pk;
    DELETE FROM iun_delivery_ids WHERE item=OLD.pk;
END;
";

// Foreign keys always cascade on PostgreSQL, so it needs no cleanup trigger. The `C` collation sorts
// IDs byte by byte, as SQLite does.
const POSTGRES_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS iun_items (
    pk BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
    id TEXT COLLATE "C" NOT NULL, owner TEXT, kind TEXT NOT NULL,
    category TEXT, group_key TEXT, context TEXT, unique_key TEXT,
    message TEXT NOT NULL, history TEXT NOT NULL DEFAULT '{}', keyed BOOLEAN NOT NULL DEFAULT FALSE,
    collapses_until BIGINT, quiet BOOLEAN NOT NULL DEFAULT FALSE, throttled BOOLEAN NOT NULL DEFAULT FALSE,
    created BIGINT NOT NULL, audience TEXT, expires BIGINT,
    UNIQUE (owner,id), UNIQUE(owner,unique_key)
);
CREATE UNIQUE INDEX IF NOT EXISTS iun_public_id ON iun_items(id) WHERE owner IS NULL;
CREATE INDEX IF NOT EXISTS iun_owner_time ON iun_items(owner,created DESC,id DESC);
CREATE INDEX IF NOT EXISTS iun_collapsible ON iun_items(owner,group_key,context,collapses_until DESC);
CREATE TABLE IF NOT EXISTS iun_state (
    item BIGINT NOT NULL REFERENCES iun_items(pk) ON DELETE CASCADE,
    owner TEXT NOT NULL, read BIGINT, seen BIGINT, archived BIGINT, snoozed BIGINT,
    result TEXT, dismissed BIGINT, PRIMARY KEY(item, owner)
);
CREATE TABLE IF NOT EXISTS iun_delivery_ids (
    owner TEXT NOT NULL, delivery TEXT NOT NULL, item BIGINT NOT NULL REFERENCES iun_items(pk) ON DELETE CASCADE,
    PRIMARY KEY(owner,delivery)
);
CREATE INDEX IF NOT EXISTS iun_delivery_item ON iun_delivery_ids(item);
CREATE TABLE IF NOT EXISTS iun_mutes (owner TEXT NOT NULL, group_key TEXT NOT NULL, PRIMARY KEY(owner,group_key));
CREATE TABLE IF NOT EXISTS iun_throttles (owner TEXT NOT NULL, category TEXT NOT NULL, hits BIGINT NOT NULL,
    expires BIGINT NOT NULL, PRIMARY KEY(owner,category));
"#;

#[derive(Serialize, Deserialize)]
struct Cursor {
    created: i64,
    id: String,
    #[serde(default)]
    previous: bool,
}
impl Cursor {
    fn from_row(row: &Item, previous: bool) -> Result<String, sqlx::Error> {
        Ok(URL_SAFE_NO_PAD.encode(encode(&Self {
            created: row.created,
            id: row.id.clone(),
            previous,
        })?))
    }
}

fn encode<T: Serialize>(value: &T) -> Result<String, sqlx::Error> {
    serde_json::to_string(value).map_err(|e| sqlx::Error::Encode(Box::new(e)))
}
fn decode<T: serde::de::DeserializeOwned>(value: &str) -> Result<T, sqlx::Error> {
    serde_json::from_str(value).map_err(|e| sqlx::Error::Decode(Box::new(e)))
}
fn now() -> i64 {
    Timestamp::now().as_second()
}
fn number(row: &Row, column: &str) -> Result<u64, sqlx::Error> {
    u64::try_from(row.try_get::<i64>(column)?).map_err(|e| sqlx::Error::Decode(Box::new(e)))
}

fn item(row: &Row) -> Result<Item, sqlx::Error> {
    Ok(Item {
        pk: row.try_get("pk")?,
        id: row.try_get("id")?,
        kind: row.try_get("kind")?,
        category: row.try_get("category")?,
        group: row.try_get("group_key")?,
        context: row.try_get("context")?,
        message: decode(row.try_get("message")?)?,
        history: decode(row.try_get("history")?)?,
        collapsed: row.try_get::<Option<i64>>("collapses_until")?.is_some(),
        keyed: row.try_get("keyed")?,
        announcement: row.try_get::<Option<&str>>("owner")?.is_none(),
        muted: row.try_get("muted")?,
        flags: DeliveryFlags {
            quiet: row.try_get("quiet")?,
            throttled: row.try_get("throttled")?,
        },
        created: row.try_get("created")?,
        expires: row.try_get("expires")?,
        state: ItemState {
            read: row.try_get("read")?,
            seen: row.try_get("seen")?,
            archived: row.try_get("archived")?,
            snoozed: row.try_get("snoozed")?,
            result: row
                .try_get::<Option<&str>>("result")?
                .map(decode)
                .transpose()?,
        },
    })
}

#[derive(Clone, Copy)]
enum Projection {
    Item,
    State,
}

/// Counts and bulk operations only read state columns; avoid loading large message histories into their CTE.
fn visible(
    scope: &InboxScope,
    at: i64,
    across_contexts: bool,
    projection: Projection,
    dialect: Dialect,
) -> Result<Query, sqlx::Error> {
    let mut q = query("WITH visible AS (SELECT ");
    match projection {
        Projection::Item => q.push("i.*, s.result, (m.group_key IS NOT NULL) AS muted"),
        Projection::State => q.push("i.pk, i.id, i.category, i.created"),
    };
    q.push(
        ", s.read, s.seen, s.archived, s.snoozed FROM iun_items i
        LEFT JOIN iun_state s ON s.item = i.pk AND s.owner = ",
    )
    .push_bind(scope.owner.clone());
    if matches!(projection, Projection::Item) {
        q.push(" LEFT JOIN iun_mutes m ON m.group_key = i.group_key AND m.owner = ")
            .push_bind(scope.owner.clone());
    }
    q.push(" WHERE (i.owner=").push_bind(scope.owner.clone());
    if !across_contexts && let Some(ctx) = &scope.context {
        q.push(" AND (i.context IS NULL OR i.context=")
            .push_bind(ctx.clone())
            .push(")");
    }
    q.push(") OR (i.owner IS NULL AND s.dismissed IS NULL AND (i.expires IS NULL OR i.expires>")
        .push_bind(at);
    q.push(") AND (i.context IS NULL OR i.context=")
        .push_bind(scope.context.clone())
        .push(")");
    q.push(" AND (i.audience IS NULL OR i.audience IN (")
        .push_bound(dialect.json_strings(), encode(&scope.audiences)?)
        .push("))");
    q.push(" AND (i.category IS NULL OR i.category NOT IN (")
        .push_bound(dialect.json_strings(), encode(&scope.disabled_categories)?)
        .push(")))) ");
    Ok(q)
}

fn active(q: &mut Query, at: i64) {
    q.push("archived IS NULL AND (snoozed IS NULL OR snoozed<=")
        .push_bind(at)
        .push(")");
}

async fn get_item(
    conn: &mut Conn,
    scope: &InboxScope,
    id: &str,
    at: i64,
) -> Result<Option<Item>, sqlx::Error> {
    let mut q = visible(scope, at, true, Projection::Item, conn.dialect())?;
    q.push("SELECT * FROM visible WHERE id=")
        .push_bind(id)
        .push(" ORDER BY owner IS NULL LIMIT 1");
    q.fetch_optional(conn).await?.as_ref().map(item).transpose()
}

impl InboxStore {
    /// Create a store on this pool, a `SqlitePool` or a `PgPool`. Call `migrate` before the first
    /// read or write.
    pub fn new(pool: impl Into<Pool>) -> Self {
        Self { pool: pool.into() }
    }

    /// Create the inbox tables and indexes, and SQLite's cleanup trigger, when they do not exist
    /// yet.
    pub async fn migrate(&self) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin_write().await?;
        tx.execute_script(tx.dialect().pick(SQLITE_SCHEMA, POSTGRES_SCHEMA))
            .await?;
        tx.commit().await
    }

    /// Return the scope's [`InboxCounts`] as a JSON object.
    pub async fn summary(&self, scope: &InboxScope) -> Result<Value, sqlx::Error> {
        Ok(json!(self.counts(scope).await?))
    }

    /// Read counts using an already resolved inbox scope.
    pub async fn counts(&self, scope: &InboxScope) -> Result<InboxCounts, sqlx::Error> {
        let mut conn = self.pool.acquire().await?;
        Self::counts_at(&mut conn, scope, now(), revision()).await
    }

    async fn counts_at(
        conn: &mut Conn,
        scope: &InboxScope,
        at: i64,
        rev: i64,
    ) -> Result<InboxCounts, sqlx::Error> {
        let mut q = visible(scope, at, false, Projection::State, conn.dialect())?;
        q.push("SELECT category, COUNT(*) FILTER (WHERE read IS NULL) unread, COUNT(*) FILTER (WHERE seen IS NULL) unseen, NULL AS id, NULL AS created FROM visible WHERE ");
        active(&mut q, at);
        q.push(" GROUP BY category UNION ALL SELECT NULL,0,0,id,created FROM visible WHERE created=(SELECT MAX(created) FROM visible) ORDER BY id");
        let rows = q.fetch_all(conn).await?;
        let mut counts = InboxCounts {
            context: scope.context.clone(),
            revision: rev,
            ..Default::default()
        };
        let mut latest = None;
        for row in rows {
            if let Some(id) = row.try_get::<Option<String>>("id")? {
                counts.latest_ids.push(id);
                latest = row.try_get::<Option<i64>>("created")?;
            } else {
                let count = number(&row, "unread")?;
                counts.unread += count;
                counts.unseen += number(&row, "unseen")?;
                if count > 0
                    && let Some(category) = row.try_get::<Option<String>>("category")?
                {
                    counts.categories.insert(category, count);
                }
            }
        }
        counts.latest = latest
            .map(Timestamp::from_second)
            .transpose()
            .map_err(|e| invalid(e.to_string()))?;
        Ok(counts)
    }

    /// Return a page of the scope's items as the JSON endpoint's `items`, `nextCursor` and
    /// `counts`. Fails when `per_page` is not from 1 to 100.
    pub async fn page(
        &self,
        scope: &InboxScope,
        options: &ListOptions,
    ) -> Result<Value, sqlx::Error> {
        let page = self.paginate(scope, options).await?;
        Ok(json!({"items": page.items, "nextCursor": page.next_cursor, "counts": page.counts}))
    }

    /// Return a cursor page of the scope's items, with the counts read in the same transaction.
    /// Fails when `per_page` is not from 1 to 100.
    pub async fn paginate(
        &self,
        scope: &InboxScope,
        options: &ListOptions,
    ) -> Result<InboxPage, sqlx::Error> {
        if !(1..=100).contains(&options.per_page) {
            return Err(invalid("per_page must be from 1 to 100"));
        }
        let cursor: Option<Cursor> = options
            .cursor
            .as_deref()
            .and_then(|value| URL_SAFE_NO_PAD.decode(value).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let mut tx = self.pool.begin_read().await?;
        let (at, rev) = (now(), revision());
        let counts = Self::counts_at(&mut tx, scope, at, rev).await?;
        let dialect = tx.dialect();
        let mut q = visible(scope, at, false, Projection::Item, dialect)?;
        q.push("SELECT * FROM visible WHERE ");
        match options.filter.as_str() {
            "archived" => {
                q.push("archived IS NOT NULL");
            }
            "snoozed" => {
                q.push("archived IS NULL AND snoozed>").push_bind(at);
            }
            filter => {
                active(&mut q, at);
                if filter == "unread" {
                    q.push(" AND read IS NULL");
                }
            }
        }
        for cat in [&options.category, &options.tab_category]
            .into_iter()
            .flatten()
        {
            q.push(" AND category=").push_bind(cat.clone());
        }
        for (field, val) in &options.tab_data {
            if dialect == Dialect::Sqlite {
                // Compare JSON types as well: SQLite otherwise equates true with integer 1.
                q.push(" AND EXISTS (SELECT 1 FROM json_each(message,'$.meta') t WHERE t.key=")
                    .push_bind(field)
                    .push(" AND t.value=json_extract(")
                    .push_bind(encode(val)?)
                    .push(",'$') AND t.type=json_type(")
                    .push_bind(encode(val)?)
                    .push(",'$'))");
            } else {
                q.push(" AND CAST(message AS jsonb)->'meta'->")
                    .push_bind(field)
                    .push("=CAST(")
                    .push_bind(encode(val)?)
                    .push(" AS jsonb)");
            }
        }
        let previous = cursor.as_ref().is_some_and(|c| c.previous);
        if let Some(c) = &cursor {
            q.push(if previous {
                " AND (created,id)>("
            } else {
                " AND (created,id)<("
            })
            .push_bind(c.created)
            .push(",")
            .push_bind(c.id.clone())
            .push(")");
        }
        let order = if previous {
            " ORDER BY created ASC,id ASC LIMIT "
        } else {
            " ORDER BY created DESC,id DESC LIMIT "
        };
        q.push(order).push_bind(i64::from(options.per_page) + 1);
        let mut rows = q.fetch_all(&mut tx).await?;
        tx.commit().await?;
        let has_more = rows.len() > options.per_page as usize;
        rows.truncate(options.per_page as usize);
        if previous {
            rows.reverse();
        }
        let rows: Vec<_> = rows.iter().map(item).collect::<Result<_, _>>()?;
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
            .collect::<Result<_, _>>()?;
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
    pub async fn find(&self, scope: &InboxScope, id: &str) -> Result<Option<Value>, sqlx::Error> {
        let mut conn = self.pool.acquire().await?;
        let rev = revision();
        get_item(&mut conn, scope, id, now())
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
    ) -> Result<RecordOutcome, sqlx::Error> {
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
    ) -> Result<RecordOutcome, sqlx::Error> {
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
    ) -> Result<RecordOutcome, sqlx::Error> {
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
    ) -> Result<RecordOutcome, sqlx::Error> {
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
    ) -> Result<RecordOutcome, sqlx::Error> {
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
    ) -> Result<RecordOutcome, sqlx::Error> {
        message.validate()?;
        let mut tx = self.pool.begin_write().await?;
        let owner = scope.owner.as_str();
        let at = import.map_or_else(now, |s| s.0);
        let key = message.key.as_ref().or(message.once.as_ref());
        let mut existing = query(
            " SELECT i.id FROM iun_items i JOIN iun_delivery_ids d ON d.item = i.pk WHERE d.owner
             = ? AND d.delivery = ?",
        )
        .bind(owner)
        .bind(id)
        .fetch_optional(&mut tx)
        .await?;
        let already_delivered = existing.is_some();
        if existing.is_none()
            && let Some(key) = key
        {
            existing = query("SELECT id FROM iun_items WHERE owner=? AND unique_key=?")
                .bind(owner)
                .bind(key)
                .fetch_optional(&mut tx)
                .await?;
        }
        if existing.is_none() && import.is_none() && message.collapse_minutes.is_some() {
            existing = query(
                " SELECT i.id FROM iun_items i LEFT JOIN iun_state s ON s.item = i.pk AND s.owner
                 = i.owner WHERE i.owner = ? AND i.context IS NOT DISTINCT FROM ? AND i.group_key = ? AND
                 i.collapses_until>? AND s.archived IS NULL AND (s.snoozed IS NULL OR
                 s.snoozed<=?) ORDER BY i.collapses_until DESC, i.pk DESC LIMIT 1",
            )
            .bind(owner)
            .bind(&message.context)
            .bind(&message.group)
            .bind(at)
            .bind(at)
            .fetch_optional(&mut tx)
            .await?;
        }
        let target = existing
            .map(|row| row.try_get::<String>("id"))
            .transpose()?;
        let mut history = History::default();
        let mut pk = None;
        if let Some(target) = target.as_deref() {
            let row = get_item(&mut tx, scope, target, at)
                .await?
                .ok_or(sqlx::Error::RowNotFound)?;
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
                let outcome = RecordOutcome {
                    item: row.serialize(scope, revision())?,
                    changed: false,
                    throttled: row.flags.throttled,
                };
                tx.commit().await?;
                return Ok(outcome);
            }
            pk = Some(row.pk);
            history = row.history;
        }
        if let (Some((limit, window)), Some(category)) = (throttle, message.category.as_ref()) {
            let hits: i64 = query(
                " INSERT INTO iun_throttles(owner, category, hits, expires) VALUES (?,?,1,?) ON
                 CONFLICT(owner, category) DO UPDATE SET hits = CASE WHEN iun_throttles.expires<=?
                 THEN 1 ELSE iun_throttles.hits+1 END, expires = CASE WHEN
                 iun_throttles.expires<=? THEN excluded.expires ELSE iun_throttles.expires END
                 RETURNING hits",
            )
            .bind(owner)
            .bind(category)
            .bind(at + i64::from(window))
            .bind(at)
            .bind(at)
            .fetch_scalar(&mut tx)
            .await?;
            flags.throttled = hits > i64::from(limit);
        }
        history.add(id, message);
        let encoded = encode(message)?;
        let stored_history = encode(&history)?;
        let pk = if let Some(pk) = pk {
            query(
                " UPDATE iun_items SET kind = ?, category = ?, group_key = ?, context = ?, message
                 = ?, history = ?, created = ?, quiet = ?, throttled = ? WHERE pk = ?",
            )
            .bind(kind)
            .bind(&message.category)
            .bind(&message.group)
            .bind(&message.context)
            .bind(encoded)
            .bind(stored_history)
            .bind(at)
            .bind(flags.quiet)
            .bind(flags.throttled)
            .bind(pk)
            .execute(&mut tx)
            .await?;
            query(
                " UPDATE iun_state SET read = NULL, seen = NULL, result = NULL, archived = CASE
                 WHEN ? THEN NULL ELSE archived END, snoozed = CASE WHEN ? THEN NULL ELSE snoozed
                 END WHERE item = ? AND owner = ?",
            )
            .bind(message.key.is_some())
            .bind(message.key.is_some())
            .bind(pk)
            .bind(owner)
            .execute(&mut tx)
            .await?;
            pk
        } else {
            let end = if import.is_none() {
                message.collapse_minutes.map(|m| at + i64::from(m) * 60)
            } else {
                None
            };
            let pk = query(
                " INSERT INTO iun_items(id, owner, kind, category, group_key, context, unique_key,
                 message, history, keyed, collapses_until, quiet, throttled, created) VALUES
                 (?,?,?,?,?,?,?,?,?,?,?,?,?,?) RETURNING pk",
            )
            .bind(id)
            .bind(owner)
            .bind(kind)
            .bind(&message.category)
            .bind(&message.group)
            .bind(&message.context)
            .bind(key)
            .bind(encoded)
            .bind(stored_history)
            .bind(message.key.is_some())
            .bind(end)
            .bind(flags.quiet)
            .bind(flags.throttled)
            .bind(at)
            .fetch_scalar(&mut tx)
            .await?;
            if let Some((sent, read)) = import {
                query("INSERT INTO iun_state(item,owner,read,seen) VALUES(?,?,?,?)")
                    .bind(pk)
                    .bind(owner)
                    .bind(read)
                    .bind(sent)
                    .execute(&mut tx)
                    .await?;
            }
            pk
        };
        query("INSERT INTO iun_delivery_ids(owner,delivery,item) VALUES(?,?,?)")
            .bind(owner)
            .bind(id)
            .bind(pk)
            .execute(&mut tx)
            .await?;
        let row = get_item(&mut tx, scope, target.as_deref().unwrap_or(id), at)
            .await?
            .ok_or(sqlx::Error::RowNotFound)?;
        let item = row.serialize(scope, revision())?;
        tx.commit().await?;
        Ok(RecordOutcome {
            item,
            changed: true,
            throttled: flags.throttled,
        })
    }

    /// Resolve an original delivery after it collapsed into a row or replaced one by key.
    pub async fn lookup(
        &self,
        owner: &str,
        delivery_id: &str,
    ) -> Result<Option<StoredDelivery>, sqlx::Error> {
        let mut q = visible(
            &InboxScope::new(owner),
            now(),
            true,
            Projection::Item,
            self.pool.dialect(),
        )?;
        q.push("SELECT v.* FROM visible v JOIN iun_delivery_ids d ON d.item=v.pk WHERE d.owner=")
            .push_bind(owner)
            .push(" AND d.delivery=")
            .push_bind(delivery_id);
        let Some(row) = q.fetch_optional(&self.pool).await? else {
            return Ok(None);
        };
        let row = item(&row)?;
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
    pub async fn find_notification(
        &self,
        owner: &str,
        id: &str,
    ) -> Result<Option<Value>, sqlx::Error> {
        self.find_personal(&InboxScope::new(owner), id).await
    }
    /// Return a personal notification by ID from any context, serialized for the scope, or
    /// `None`. Announcements are not returned.
    pub async fn find_personal(
        &self,
        scope: &InboxScope,
        id: &str,
    ) -> Result<Option<Value>, sqlx::Error> {
        let mut q = visible(scope, now(), true, Projection::Item, self.pool.dialect())?;
        q.push("SELECT * FROM visible WHERE owner IS NOT NULL AND id=")
            .push_bind(id);
        q.fetch_optional(&self.pool)
            .await?
            .as_ref()
            .map(|r| item(r)?.serialize(scope, revision()))
            .transpose()
    }

    /// Return whether the owner muted the thread of this group key.
    pub async fn muted(&self, owner: &str, group: &str) -> Result<bool, sqlx::Error> {
        query("SELECT EXISTS(SELECT 1 FROM iun_mutes WHERE owner=? AND group_key=?)")
            .bind(owner)
            .bind(group)
            .fetch_scalar(&self.pool)
            .await
    }

    /// Mute or unmute the owner's thread of this group key.
    pub async fn set_muted(
        &self,
        owner: &str,
        group: &str,
        muted: bool,
    ) -> Result<(), sqlx::Error> {
        Self::write_mute(&mut self.pool.acquire().await?, owner, group, muted).await
    }
    async fn write_mute(
        conn: &mut Conn,
        owner: &str,
        group: &str,
        muted: bool,
    ) -> Result<(), sqlx::Error> {
        if muted {
            query("INSERT INTO iun_mutes(owner,group_key) VALUES (?,?) ON CONFLICT DO NOTHING")
                .bind(owner)
                .bind(group)
                .execute(conn)
                .await?;
        } else {
            query("DELETE FROM iun_mutes WHERE owner=? AND group_key=?")
                .bind(owner)
                .bind(group)
                .execute(conn)
                .await?;
        }
        Ok(())
    }

    pub(crate) async fn read_personal(
        &self,
        scope: &InboxScope,
        id: &str,
    ) -> Result<Option<ReadNotification>, sqlx::Error> {
        let mut tx = self.pool.begin_write().await?;
        let at = now();
        let Some(mut item) = get_item(&mut tx, scope, id, at).await? else {
            return Ok(None);
        };
        if item.announcement {
            return Ok(None);
        }
        let change = if item.state.read.is_none() {
            Self::apply(&mut tx, scope, &mut item, Mutation::Read, at, false).await?;
            Some(item.state_change(scope)?)
        } else {
            None
        };
        tx.commit().await?;
        Ok(Some(ReadNotification {
            url: item.message.url,
            change,
        }))
    }

    /// Apply a mutation to one visible item and return the change for the recipient's sessions.
    /// Returns `None` when the item is not visible, or for mute, unmute or complete on an
    /// announcement.
    pub async fn mutate(
        &self,
        scope: &InboxScope,
        id: &str,
        action: Mutation,
    ) -> Result<Option<Value>, sqlx::Error> {
        let mut tx = self.pool.begin_write().await?;
        let at = now();
        let Some(mut target) = get_item(&mut tx, scope, id, at).await? else {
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
                Self::write_mute(&mut tx, &scope.owner, group, muted).await?;
                json!({"kind":"mute","group":group,"muted":muted})
            }
            Mutation::Delete => {
                Self::delete_one(&mut tx, scope, &target, at).await?;
                json!({"kind":"delete","ids":[id]})
            }
            action => {
                if target.announcement && matches!(action, Mutation::Complete(_)) {
                    return Ok(None);
                }
                Self::apply(&mut tx, scope, &mut target, action, at, false).await?;
                target.state_change(scope)?
            }
        };
        tx.commit().await?;
        Ok(Some(change))
    }

    async fn delete_one(
        conn: &mut Conn,
        scope: &InboxScope,
        target: &Item,
        at: i64,
    ) -> Result<(), sqlx::Error> {
        if target.announcement {
            query(
                "INSERT INTO iun_state(item,owner,dismissed) VALUES(?,?,?) ON CONFLICT(item,owner)
                DO UPDATE SET dismissed=excluded.dismissed",
            )
            .bind(target.pk)
            .bind(&scope.owner)
            .bind(at)
            .execute(conn)
            .await?;
        } else {
            query("DELETE FROM iun_items WHERE pk=?")
                .bind(target.pk)
                .execute(conn)
                .await?;
        }
        Ok(())
    }

    async fn apply(
        conn: &mut Conn,
        scope: &InboxScope,
        target: &mut Item,
        action: Mutation,
        at: i64,
        bulk: bool,
    ) -> Result<(), sqlx::Error> {
        let state = &mut target.state;
        match action {
            Mutation::Read => {
                if state.read.is_none() {
                    state.read = Some(at);
                    if bulk {
                        state.seen = Some(at);
                    } else {
                        state.seen.get_or_insert(at);
                    }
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
        Self::write_state(conn, target.pk, &scope.owner, state).await
    }

    async fn write_state(
        conn: &mut Conn,
        pk: i64,
        owner: &str,
        state: &ItemState,
    ) -> Result<(), sqlx::Error> {
        query(
            " INSERT INTO iun_state(item, owner, read, seen, archived, snoozed, result)
             VALUES(?,?,?,?,?,?,?) ON CONFLICT(item, owner) DO UPDATE SET read = excluded.read,
             seen = excluded.seen, archived = excluded.archived, snoozed = excluded.snoozed,
             result = excluded.result",
        )
        .bind(pk)
        .bind(owner)
        .bind(state.read)
        .bind(state.seen)
        .bind(state.archived)
        .bind(state.snoozed)
        .bind(state.result.as_ref().map(encode).transpose()?)
        .execute(conn)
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
    ) -> Result<Value, sqlx::Error> {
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
        let mut tx = self.pool.begin_write().await?;
        let mut q = visible(scope, at, false, Projection::Item, tx.dialect())?;
        q.push("SELECT * FROM visible WHERE id IN (")
            .push_bound(tx.dialect().json_strings(), encode(&ids)?)
            .push(") ORDER BY pk");
        let rows = q.fetch_all(&mut tx).await?;
        let mut changed = Vec::new();
        for row in rows {
            let mut item = item(&row)?;
            if action == Mutation::Delete {
                Self::delete_one(&mut tx, scope, &item, at).await?;
            } else {
                Self::apply(&mut tx, scope, &mut item, action, at, false).await?;
            }
            changed.push(item.id);
        }
        tx.commit().await?;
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
    ) -> Result<Value, sqlx::Error> {
        let timestamp = iso(before)?;
        let at = now();
        let dialect = self.pool.dialect();
        let mut q = visible(scope, at, false, Projection::State, dialect)?;
        // SQLite materializes the selection on INSERT ... SELECT so rows changed by this statement cannot re-enter.
        q.push("INSERT INTO iun_state(item,owner,");
        match action {
            Mutation::Read => q.push("read,seen"),
            Mutation::Seen => q.push("seen"),
            Mutation::Archive => q.push("archived"),
            _ => return Err(invalid("unsupported bulk action")),
        };
        q.push(") SELECT pk,")
            .push_bind(scope.owner.clone())
            .push(",")
            .push_bind(at);
        if action == Mutation::Read {
            q.push(",").push_bind(at);
        }
        q.push(" FROM visible WHERE ");
        if let Some(ids) = ids {
            q.push("(created<")
                .push_bind(before)
                .push(" OR (created=")
                .push_bind(before)
                .push(" AND id IN (")
                .push_bound(dialect.json_strings(), encode(&ids)?)
                .push(")))");
        } else {
            q.push("created<=").push_bind(before);
        }
        if let Some(category) = category {
            q.push(" AND category=").push_bind(category);
        }
        match action {
            Mutation::Seen => {
                q.push(
                    " AND seen IS NULL ON CONFLICT(item,owner) DO UPDATE SET seen=excluded.seen",
                );
            }
            Mutation::Read => {
                q.push(" AND read IS NULL AND ");
                active(&mut q, at);
                q.push(
                    " ON CONFLICT(item,owner) DO UPDATE SET read=excluded.read,seen=excluded.seen",
                );
            }
            Mutation::Archive => {
                q.push(" AND archived IS NULL");
                if only_read {
                    q.push(" AND read IS NOT NULL");
                }
                q.push(" ON CONFLICT(item,owner) DO UPDATE SET archived=excluded.archived");
            }
            _ => unreachable!(),
        }
        q.execute(&self.pool).await?;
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
    ) -> Result<bool, sqlx::Error> {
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
    ) -> Result<u64, sqlx::Error> {
        self.edit_content(owner, key, message, true).await
    }
    async fn edit_content(
        &self,
        owner: Option<&str>,
        key: &str,
        message: &InboxMessage,
        by_key: bool,
    ) -> Result<u64, sqlx::Error> {
        // Routing/delivery metadata belongs to the stored event. Replace only the content that readers see.
        let mut tx = self.pool.begin_write().await?;
        let mut q = query("SELECT pk,message FROM iun_items WHERE owner IS NOT NULL");
        if let Some(owner) = owner {
            q.push(" AND owner=").push_bind(owner);
        }
        q.push(if by_key {
            " AND unique_key="
        } else {
            " AND id="
        })
        .push_bind(key);
        let rows = q.fetch_all(&mut tx).await?;
        for row in &rows {
            let mut content: InboxMessage = decode(row.try_get("message")?)?;
            Self::replace_content(&mut content, message);
            query("UPDATE iun_items SET message=? WHERE pk=?")
                .bind(encode(&content)?)
                .bind(row.try_get::<i64>("pk")?)
                .execute(&mut tx)
                .await?;
        }
        tx.commit().await?;
        Ok(rows.len() as u64)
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
    ) -> Result<Vec<ChangedItem>, sqlx::Error> {
        let mut tx = self.pool.begin_write().await?;
        let rows = query(
            "SELECT i.*, s.read, s.seen, s.archived, s.snoozed, s.result,
                    (m.group_key IS NOT NULL) AS muted
             FROM iun_items i
             LEFT JOIN iun_state s ON s.item = i.pk AND s.owner = i.owner
             LEFT JOIN iun_mutes m ON m.group_key = i.group_key AND m.owner = i.owner
             WHERE i.owner IS NOT NULL AND (? IS NULL OR i.owner = ?) AND i.unique_key = ?",
        )
        .bind(owner)
        .bind(owner)
        .bind(key)
        .fetch_all(&mut tx)
        .await?;
        let mut changed = Vec::with_capacity(rows.len());
        for row in rows {
            let owner = row.try_get::<String>("owner")?;
            let mut item = item(&row)?;
            match change {
                KeyChange::Update(message) => {
                    Self::replace_content(&mut item.message, message);
                    query("UPDATE iun_items SET message = ? WHERE pk = ?")
                        .bind(encode(&item.message)?)
                        .bind(item.pk)
                        .execute(&mut tx)
                        .await?;
                }
                KeyChange::Result(result) => {
                    item.state.result = result.map(
                        |(label, replacements)| json!({"label": label, "translate": replacements}),
                    );
                    Self::write_state(&mut tx, item.pk, &owner, &item.state).await?;
                }
                KeyChange::Retract => {
                    query("DELETE FROM iun_items WHERE pk = ?")
                        .bind(item.pk)
                        .execute(&mut tx)
                        .await?;
                }
            }
            changed.push(ChangedItem::new(owner, item)?);
        }
        tx.commit().await?;
        Ok(changed)
    }
    /// Delete the owner's personal notification with this ID and return whether it existed.
    pub async fn retract(&self, owner: &str, id: &str) -> Result<bool, sqlx::Error> {
        Ok(query("DELETE FROM iun_items WHERE owner=? AND id=?")
            .bind(owner)
            .bind(id)
            .execute(&self.pool)
            .await?
            > 0)
    }
    /// Delete the personal notifications stored under this `key` or `once` key, for one owner or
    /// every owner, and return how many were deleted.
    pub async fn retract_by_key(&self, owner: Option<&str>, key: &str) -> Result<u64, sqlx::Error> {
        query(
            " DELETE FROM iun_items WHERE owner IS NOT NULL AND (? IS NULL OR owner = ?) AND
             unique_key = ?",
        )
        .bind(owner)
        .bind(owner)
        .bind(key)
        .execute(&self.pool)
        .await
    }

    /// Set a translated outcome; passing None restores the action buttons.
    pub async fn set_result(
        &self,
        owner: &str,
        id: &str,
        result: Option<(&str, &serde_json::Map<String, Value>)>,
    ) -> Result<bool, sqlx::Error> {
        let encoded = result
            .map(|(label, repl)| encode(&json!({"label":label,"translate":repl})))
            .transpose()?;
        Ok(query(
            " INSERT INTO iun_state(item, owner, result) SELECT pk, owner,? FROM iun_items WHERE
             owner = ? AND id = ? ON CONFLICT(item, owner) DO UPDATE SET result = excluded.result",
        )
        .bind(encoded)
        .bind(owner)
        .bind(id)
        .execute(&self.pool)
        .await?
            > 0)
    }

    /// Complete or revert every occurrence of a logical key, optionally for just one recipient.
    pub async fn set_result_by_key(
        &self,
        owner: Option<&str>,
        key: &str,
        result: Option<(&str, &serde_json::Map<String, Value>)>,
    ) -> Result<u64, sqlx::Error> {
        let encoded = result
            .map(|(label, replacements)| {
                encode(&json!({"label": label, "translate": replacements}))
            })
            .transpose()?;
        query(
            "INSERT INTO iun_state(item, owner, result)
             SELECT pk, owner, ? FROM iun_items
             WHERE owner IS NOT NULL AND (? IS NULL OR owner = ?) AND unique_key = ?
             ON CONFLICT(item,owner) DO UPDATE SET result = excluded.result",
        )
        .bind(encoded)
        .bind(owner)
        .bind(owner)
        .bind(key)
        .execute(&self.pool)
        .await
    }

    /// A due snooze moves a personal row back to the top once, at its scheduled time.
    pub async fn unsnooze_due(&self, at: i64) -> Result<u64, sqlx::Error> {
        Ok(self.unsnooze_due_items(at).await?.len() as u64)
    }

    /// Reopen due personal notifications atomically; overlapping runs return each restored row once.
    pub async fn unsnooze_due_items(&self, at: i64) -> Result<Vec<ChangedItem>, sqlx::Error> {
        let mut tx = self.pool.begin_write().await?;
        let rows = query(
            "SELECT i.*, s.read, s.seen, s.archived, s.snoozed, s.result,
                    (m.group_key IS NOT NULL) AS muted
             FROM iun_items i JOIN iun_state s ON s.item = i.pk AND s.owner = i.owner
             LEFT JOIN iun_mutes m ON m.group_key = i.group_key AND m.owner = i.owner
             WHERE s.archived IS NULL AND s.snoozed <= ? ORDER BY s.snoozed,i.pk",
        )
        .bind(at)
        .fetch_all(&mut tx)
        .await?;
        let mut changed = Vec::with_capacity(rows.len());
        for row in rows {
            let owner = row.try_get::<String>("owner")?;
            let mut item = item(&row)?;
            item.created = row.try_get("snoozed")?;
            item.state.read = None;
            item.state.seen = None;
            item.state.snoozed = None;
            query("UPDATE iun_items SET created = ? WHERE pk = ?")
                .bind(item.created)
                .bind(item.pk)
                .execute(&mut tx)
                .await?;
            Self::write_state(&mut tx, item.pk, &owner, &item.state).await?;
            changed.push(ChangedItem::new(owner, item)?);
        }
        tx.commit().await?;
        Ok(changed)
    }
    /// Delete the announcements that expired by `at` and every item created before `older_than`,
    /// both Unix seconds, and return how many were deleted. `None` keeps old items.
    pub async fn prune(&self, at: i64, older_than: Option<i64>) -> Result<u64, sqlx::Error> {
        query("DELETE FROM iun_items WHERE (owner IS NULL AND expires<=?) OR created<?")
            .bind(at)
            .bind(older_than)
            .execute(&self.pool)
            .await
    }
}
