//! Inbox messages, recipient scopes, list options and the item state the store reads and writes.
use std::collections::BTreeSet;
use std::sync::Arc;

use indexmap::IndexMap;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// A JSON object keyed by name: translation replacements, `with` data or a tab's data filter.
pub type Replacements = Map<String, Value>;

/// Counts and latest activity visible in a recipient's inbox.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxCounts {
    /// Unread items that are neither archived nor snoozed, announcements included.
    pub unread: u64,
    /// Unseen items that are neither archived nor snoozed, announcements included.
    pub unseen: u64,
    /// Unread notifications per category. Categories with no unread items are omitted.
    pub categories: IndexMap<String, u64>,
    /// Creation time of the newest visible item.
    pub latest: Option<Timestamp>,
    /// All visible item IDs tied at `latest`.
    pub latest_ids: Vec<String>,
    /// The server time, in microseconds, when the counts were read.
    pub revision: i64,
    /// The scope's team or tenant context, or `None` (and left out of the JSON) without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
}

/// The application resolves the owner, context and audience memberships from its authenticated request.
#[derive(Clone)]
pub struct InboxScope {
    /// The recipient's owner key, the JSON array `["kind","id"]` from `Recipient::owner`.
    pub owner: String,
    /// The current team or tenant context. Lists and counts leave out items of other contexts;
    /// without one, they include every personal notification but only context-free announcements.
    pub context: Option<String>,
    /// The announcement audiences the recipient belongs to.
    pub audiences: Vec<String>,
    /// Categories whose `inbox` channel the recipient turned off. Their announcements are hidden.
    pub disabled_categories: Vec<String>,
    /// Categories silenced by a pause or outside notification hours. Their announcements are
    /// marked `quiet`.
    pub quiet_categories: Vec<String>,
    /// Silence uncategorized announcements too, for example during an account-wide pause.
    pub quiet: bool,
    /// Whether the `mute` action is offered. When `false`, no item reports `muted`.
    /// Defaults to `true`.
    pub mute_enabled: bool,
    /// Translate a key in the recipient's locale. Defaults to returning the key unchanged.
    pub translate: Arc<dyn Fn(&str) -> String + Send + Sync>,
}

impl std::fmt::Debug for InboxScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InboxScope")
            .field("owner", &self.owner)
            .field("context", &self.context)
            .field("audiences", &self.audiences)
            .field("disabled_categories", &self.disabled_categories)
            .field("quiet_categories", &self.quiet_categories)
            .field("quiet", &self.quiet)
            .field("mute_enabled", &self.mute_enabled)
            .finish_non_exhaustive()
    }
}

impl InboxScope {
    /// Create a scope for the owner key with no context, audiences or silenced categories,
    /// mute enabled and keys left untranslated.
    pub fn new(owner: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            context: None,
            audiences: vec![],
            disabled_categories: vec![],
            quiet_categories: vec![],
            quiet: false,
            mute_enabled: true,
            translate: Arc::new(str::to_owned),
        }
    }

    /// Translate a key and replace its `:name`, `:NAME` and `:Name` placeholders, as Laravel's
    /// translator does. Only string, number and bool replacements are substituted.
    pub fn text(&self, key: &str, replacements: &Replacements) -> String {
        let translated = (self.translate)(key);
        // Match the longest placeholder first and substitute in one pass so values stay literal.
        let mut tokens = Vec::new();
        for (name, value) in replacements {
            let value = match value {
                Value::String(value) => value.clone(),
                Value::Bool(_) | Value::Number(_) => value.to_string(),
                _ => continue,
            };
            let capitalized = |text: &str| {
                let mut chars = text.chars();
                chars
                    .next()
                    .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
                    .unwrap_or_default()
            };
            tokens.push((format!(":{name}"), value.clone()));
            tokens.push((format!(":{}", name.to_uppercase()), value.to_uppercase()));
            tokens.push((format!(":{}", capitalized(name)), capitalized(&value)));
        }
        tokens.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        let mut rest = translated.as_str();
        let mut output = String::new();
        while let Some(at) = rest.find(':') {
            output.push_str(&rest[..at]);
            rest = &rest[at..];
            if let Some((token, value)) = tokens.iter().find(|(token, _)| rest.starts_with(token)) {
                output.push_str(value);
                rest = &rest[token.len()..];
            } else {
                output.push(':');
                rest = &rest[1..];
            }
        }
        output.push_str(rest);
        output
    }
}

/// The filter, category and cursor of an inbox list request.
#[derive(Clone, Debug)]
pub struct ListOptions {
    /// `all`, `unread`, `archived`, `snoozed` or a custom tab key. Defaults to `all`.
    pub filter: String,
    /// List only the items of this category.
    pub category: Option<String>,
    /// The `next_cursor` or `previous_cursor` of an earlier page. An invalid cursor starts at
    /// the first page.
    pub cursor: Option<String>,
    /// The number of items on a page, from 1 to 100. Defaults to 20.
    pub per_page: u32,
    /// The category of the selected custom tab.
    pub tab_category: Option<String>,
    /// The `with` data that the selected custom tab requires. Values must match in JSON type too.
    pub tab_data: Replacements,
}

impl Default for ListOptions {
    fn default() -> Self {
        Self {
            filter: "all".into(),
            category: None,
            cursor: None,
            per_page: 20,
            tab_category: None,
            tab_data: Replacements::new(),
        }
    }
}

impl ListOptions {
    /// Resolve a list request against the configured actions and custom tabs. An unavailable
    /// filter falls back to `all`. Callers that require strict input can check `filter`.
    pub fn from_query(
        config: &crate::CenterConfig,
        requested: &str,
        category: Option<String>,
        cursor: Option<String>,
    ) -> Self {
        let tab = config.tabs.get(requested);
        let allowed = match requested {
            "all" | "unread" => true,
            "archived" => config.offers("archive"),
            "snoozed" => config.offers("snooze"),
            _ => tab.is_some(),
        };
        Self {
            filter: if allowed { requested } else { "all" }.into(),
            category,
            cursor,
            per_page: config.per_page,
            tab_category: tab.and_then(|tab| tab.category.clone()),
            tab_data: tab.map(|tab| tab.data.clone()).unwrap_or_default(),
        }
    }
}

/// A cursor page in inbox order, including both directions for an Inertia infinite scroll prop.
#[derive(Clone, Debug, Serialize)]
pub struct InboxPage {
    /// The items of the page, newest first, serialized for the recipient.
    #[serde(rename = "data")]
    pub items: Vec<Value>,
    /// The cursor of the newer items before this page, or `None` on the first page.
    #[serde(rename = "prev_cursor")]
    pub previous_cursor: Option<String>,
    /// The cursor of the older items after this page, or `None` on the last page.
    pub next_cursor: Option<String>,
    /// The valid cursor that loaded this page, or `None` for the first page. Not serialized.
    #[serde(skip)]
    pub current_cursor: Option<String>,
    /// The recipient's `InboxCounts` as JSON, read in the same transaction. Not serialized.
    #[serde(skip)]
    pub counts: Value,
}

/// A change to one or more inbox items, applied for the scope's recipient only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mutation {
    /// Mark the item as read, and as seen if it is unseen.
    Read,
    /// Mark the item as unread.
    Unread,
    /// Mark the item as seen without reading it.
    Seen,
    /// Archive the item. Archiving again keeps the first archive time.
    Archive,
    /// Move the item out of the archive.
    Unarchive,
    /// Snooze the item until this Unix time, in seconds.
    Snooze(i64),
    /// End the item's snooze.
    Unsnooze,
    /// Delete a personal notification, or dismiss an announcement for this recipient.
    Delete,
    /// Mute the thread of the item's group key. Fails when the item has no group.
    Mute,
    /// Unmute the thread of the item's group key.
    Unmute,
    /// Save the result of the action at this index. Fails when that action has no result.
    Complete(usize),
}

impl Mutation {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Unread => "unread",
            Self::Seen => "seen",
            Self::Archive => "archive",
            Self::Unarchive => "unarchive",
            Self::Snooze(_) => "snooze",
            Self::Unsnooze => "unsnooze",
            Self::Delete => "delete",
            Self::Mute => "mute",
            Self::Unmute => "unmute",
            Self::Complete(_) => "complete",
        }
    }
}

/// Who caused a notification, such as a user or an external service.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Actor {
    /// A stable identifier, such as a user ID. Collapsed notifications count distinct actors by
    /// this key, or by name when it is `None`. Not sent to the browser.
    pub key: Option<String>,
    /// The name shown in the notification and in `:actors`.
    pub name: Option<String>,
    /// The URL of the actor's avatar image.
    pub avatar: Option<String>,
}

impl Actor {
    /// Create an actor with only a name, such as an external service.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::default()
        }
    }
    fn identity(&self) -> Option<String> {
        self.key
            .as_ref()
            .map(|key| format!("id:{key}"))
            .or_else(|| self.name.as_ref().map(|name| format!("name:{name}")))
    }
    fn wire(&self) -> Value {
        let mut actor = Map::new();
        if let Some(name) = &self.name {
            actor.insert("name".into(), json!(name));
        }
        if let Some(avatar) = &self.avatar {
            actor.insert("avatar".into(), json!(avatar));
        }
        Value::Object(actor)
    }
}

/// Keep untranslated content and replacements together until the recipient reads the notification.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InboxMessage {
    /// The title, or its translation key, with optional `:name` placeholders.
    pub title: String,
    /// Replacements for the title's placeholders.
    pub title_replace: Replacements,
    /// The text below the title, or its translation key.
    pub body: Option<String>,
    /// Replacements for the body's placeholders.
    pub body_replace: Replacements,
    /// The name of an icon from the component's `icons` prop or an icon resolver.
    pub icon: Option<String>,
    /// The URL of an image shown below the body.
    pub image: Option<String>,
    /// The URL visited with Inertia when the user opens the notification, which marks it as read.
    pub url: Option<String>,
    /// The action buttons as JSON objects, with their translation replacements under `translate`.
    pub actions: Vec<Value>,
    /// Who caused the notification.
    pub actor: Option<Actor>,
    /// The preference category, used by the category filter, custom tabs, the throttle and the
    /// recipient's channel preferences.
    pub category: Option<String>,
    /// The thread key of related notifications, used for grouping, collapsing and muting.
    pub group: Option<String>,
    /// The team or tenant context that the notification belongs to.
    pub context: Option<String>,
    /// The toast type to show the notification as, such as `success`, or `None` for no toast.
    pub toast: Option<String>,
    /// Extra frontend data from `with`, available as `item.data`.
    pub meta: Replacements,
    /// A stable key. A later message with the same key replaces the recipient's stored notification.
    pub key: Option<String>,
    /// A key under which the notification is stored and sent only once per recipient.
    pub once: Option<String>,
    /// Minutes during which later notifications with the same group collapse into this one.
    pub collapse_minutes: Option<u32>,
    /// Whether the notification mentions the recipient directly, which reaches a muted thread.
    pub mention: bool,
    /// Whether to send web push to the recipient's subscribed devices too.
    pub push: bool,
    /// Minutes that the `waiting_channels` wait for the notification to be read.
    pub read_within: Option<u32>,
    /// Channels that send only when the notification is still unread after `read_within` minutes.
    pub waiting_channels: Vec<String>,
}

impl InboxMessage {
    /// Create a message with this title or translation key.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }
    /// Substitute a title placeholder when the inbox is read in the recipient's locale.
    #[must_use]
    pub fn title_param(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.title_replace.insert(name.into(), value.into());
        self
    }

    /// Substitute a body placeholder when the inbox is read in the recipient's locale.
    #[must_use]
    pub fn body_param(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.body_replace.insert(name.into(), value.into());
        self
    }

    /// Set the text below the title, or its translation key.
    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
    /// Set the name of an icon from the component's `icons` prop or an icon resolver.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }
    /// Show the image at this URL below the body.
    #[must_use]
    pub fn image(mut self, image: impl Into<String>) -> Self {
        self.image = Some(image.into());
        self
    }
    /// Visit this URL with Inertia when the user opens the notification, which marks it as read.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
    /// Validate a typed action and store its translation keys for the reader.
    pub fn try_action(
        self,
        action: crate::toast::ToastAction,
    ) -> Result<Self, crate::toast::ToastError> {
        Ok(self.action(action.to_inbox()?))
    }

    /// Add an action button from its JSON object as is, without validation.
    #[must_use]
    pub fn action(mut self, action: impl Into<Value>) -> Self {
        self.actions.push(action.into());
        self
    }
    /// Set who caused the notification.
    #[must_use]
    pub fn actor(mut self, actor: Actor) -> Self {
        self.actor = Some(actor);
        self
    }
    /// Set the preference category, used by the category filter, custom tabs, the throttle and
    /// the recipient's channel preferences.
    #[must_use]
    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }
    /// Set the thread key that groups related notifications, for collapsing and muting.
    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }
    /// Associate the notification with a team or tenant context.
    #[must_use]
    pub fn context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }
    /// Show the notification as a toast of this type too, such as `success` or a custom type.
    #[must_use]
    pub fn toast(mut self, kind: impl Into<String>) -> Self {
        self.toast = Some(kind.into());
        self
    }
    /// Replace the recipient's stored notification with this key instead of adding one.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
    /// Store and send the notification only once per recipient under this key.
    #[must_use]
    pub fn once(mut self, key: impl Into<String>) -> Self {
        self.once = Some(key.into());
        self
    }
    /// Collapse later notifications with the same group into this one for this many minutes.
    /// Recording fails without a group, or with a `key` or `once` key.
    #[must_use]
    pub fn collapse(mut self, minutes: u32) -> Self {
        self.collapse_minutes = Some(minutes);
        self
    }
    /// Send web push to the recipient's subscribed devices too.
    #[must_use]
    pub fn push(mut self) -> Self {
        self.push = true;
        self
    }
    /// Mark the notification as mentioning the recipient, so it reaches a muted thread.
    #[must_use]
    pub fn mention(mut self) -> Self {
        self.mention = true;
        self
    }
    /// Merge extra frontend data, available as `item.data`.
    #[must_use]
    pub fn with(mut self, data: Replacements) -> Self {
        self.meta.extend(data);
        self
    }
    /// Send the given channels only when the notification is still unread after this many
    /// minutes. Fails when `channels` includes `inbox`.
    pub fn unless_read_within(
        mut self,
        minutes: u32,
        channels: Vec<String>,
    ) -> Result<Self, sqlx::Error> {
        if channels.iter().any(|channel| channel == "inbox") {
            return Err(invalid(
                "the inbox channel cannot wait for itself to be read",
            ));
        }
        self.read_within = Some(minutes);
        self.waiting_channels = channels;
        Ok(self)
    }
    pub(crate) fn validate(&self) -> Result<(), sqlx::Error> {
        if self.collapse_minutes.is_some()
            && (self.group.is_none() || self.key.is_some() || self.once.is_some())
        {
            return Err(invalid(
                "collapse requires a group and cannot be combined with key or once",
            ));
        }
        if self
            .waiting_channels
            .iter()
            .any(|channel| channel == "inbox")
        {
            return Err(invalid(
                "the inbox channel cannot wait for itself to be read",
            ));
        }
        Ok(())
    }

    /// The stored content passed to digest transports.
    pub fn data(&self) -> Value {
        let mut data = json!({"title": self.title, "translate":{"title":self.title_replace, "body":self.body_replace}});
        for (key, value) in [
            ("body", &self.body),
            ("icon", &self.icon),
            ("image", &self.image),
            ("url", &self.url),
            ("toast", &self.toast),
        ] {
            if let Some(value) = value {
                data[key] = json!(value);
            }
        }
        if !self.actions.is_empty() {
            data["actions"] = json!(self.actions);
        }
        if let Some(actor) = &self.actor {
            data["actor"] = actor.wire();
        }
        if !self.meta.is_empty() {
            data["meta"] = json!(self.meta);
        }
        data
    }
}

/// How a delivery should alert the recipient, stored with the row.
#[derive(Clone, Copy, Debug, Default)]
pub struct DeliveryFlags {
    /// The delivery arrived during a pause or outside notification hours. The item is marked
    /// `quiet` and gets no toast or push.
    pub quiet: bool,
    /// The category's throttle was exceeded. The item is stored but gets no toast, arrival
    /// broadcast or push.
    pub throttled: bool,
}

/// The result of recording a delivery in the inbox.
#[derive(Debug)]
pub struct RecordOutcome {
    /// The stored item, serialized for the recipient.
    pub item: Value,
    /// Whether this call stored, replaced or collapsed a row. `false` when it returned an existing
    /// row unchanged, such as for a replayed delivery ID or a repeated `once` key.
    pub changed: bool,
    /// Whether the row's latest delivery exceeded its category's throttle.
    pub throttled: bool,
}

/// What became of an earlier delivery, looked up by its delivery ID.
#[derive(Debug)]
pub struct StoredDelivery {
    /// The ID of the row that holds the delivery. It differs from the delivery ID once the
    /// delivery collapsed into or replaced another row.
    pub row_id: String,
    /// Whether a later delivery with the same `key` replaced this one.
    pub superseded: bool,
    /// Whether the recipient has read the row.
    pub read: bool,
    /// Whether the recipient has archived the row.
    pub archived: bool,
    /// Whether the row's latest delivery arrived quietly.
    pub quiet: bool,
    /// Whether the row's latest delivery exceeded its category's throttle.
    pub throttled: bool,
    /// The row's current message.
    pub message: InboxMessage,
    /// For a keyed row, the delivery `ids` and `once` keys; for a collapsed row, the delivery
    /// `ids`, recent `actors` and `actor_keys`. `None` for other rows.
    pub collapsed: Option<Value>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct History {
    pub ids: Vec<String>,
    pub actor_keys: BTreeSet<String>,
    pub actors: Vec<Actor>,
    pub once: BTreeSet<String>,
}

impl History {
    pub fn add(&mut self, id: &str, message: &InboxMessage) {
        self.ids.push(id.to_owned());
        if let Some(key) = &message.once {
            self.once.insert(key.clone());
        }
        if message.collapse_minutes.is_some()
            && let Some(actor) = &message.actor
            && let Some(key) = actor.identity()
        {
            self.actor_keys.insert(key.clone());
            self.actors
                .retain(|a| a.identity().as_deref() != Some(&key));
            self.actors.insert(0, actor.clone());
            self.actors.truncate(5);
        }
    }
}

#[derive(Debug)]
pub(crate) struct Item {
    pub pk: i64,
    pub id: String,
    pub kind: String,
    pub category: Option<String>,
    pub group: Option<String>,
    pub context: Option<String>,
    pub message: InboxMessage,
    pub history: History,
    pub collapsed: bool,
    pub keyed: bool,
    pub announcement: bool,
    pub muted: bool,
    pub flags: DeliveryFlags,
    pub created: i64,
    pub expires: Option<i64>,
    pub state: ItemState,
}

#[derive(Debug, Default)]
pub(crate) struct ItemState {
    pub read: Option<i64>,
    pub seen: Option<i64>,
    pub archived: Option<i64>,
    pub snoozed: Option<i64>,
    pub result: Option<Value>,
}

pub(crate) fn invalid(text: impl Into<String>) -> sqlx::Error {
    sqlx::Error::Protocol(text.into())
}
pub(crate) fn iso(seconds: i64) -> Result<String, sqlx::Error> {
    Timestamp::from_second(seconds)
        .map(|t| t.to_string())
        .map_err(|e| invalid(e.to_string()))
}
pub(crate) fn revision() -> i64 {
    Timestamp::now().as_microsecond()
}

impl Item {
    pub fn serialize(&self, scope: &InboxScope, revision: i64) -> Result<Value, sqlx::Error> {
        let message = &self.message;
        let actor = message.actor.as_ref().map(Actor::wire);
        let (actors, actor_count) = if self.collapsed {
            (
                self.history
                    .actors
                    .iter()
                    .map(Actor::wire)
                    .collect::<Vec<_>>(),
                self.history.actor_keys.len(),
            )
        } else {
            (
                actor.clone().into_iter().collect(),
                usize::from(actor.is_some()),
            )
        };
        let name = actors
            .first()
            .and_then(|v| v["name"].as_str())
            .unwrap_or_default();
        let other = actors.get(1).and_then(|v| v["name"].as_str());
        let actors_text = match (name, actor_count, other) {
            ("", _, _) => String::new(),
            (_, n, _) if n > 2 => scope.text(
                ":name and :count others",
                &Map::from_iter([("name".into(), json!(name)), ("count".into(), json!(n - 1))]),
            ),
            (_, 2, Some(other)) => scope.text(
                ":name and :other",
                &Map::from_iter([("name".into(), json!(name)), ("other".into(), json!(other))]),
            ),
            _ => name.to_owned(),
        };
        let mut replacements = message.title_replace.clone();
        replacements.entry("actors").or_insert(json!(actors_text));
        let actions: Vec<Value> = message
            .actions
            .iter()
            .cloned()
            .map(|mut action| {
                if let Some(object) = action.as_object_mut() {
                    let translations = object.remove("translate").unwrap_or(Value::Null);
                    for field in ["label", "altText", "result"] {
                        if let Some(text) = object.get(field).and_then(Value::as_str) {
                            let value = scope
                                .text(text, translations[field].as_object().unwrap_or(&Map::new()));
                            object.insert(field.into(), json!(value));
                        }
                    }
                }
                action
            })
            .collect();
        let result = self.state.result.as_ref().and_then(|r| {
            r["label"]
                .as_str()
                .map(|s| scope.text(s, r["translate"].as_object().unwrap_or(&Map::new())))
        });
        let mut item = json!({
            "id": self.id,
            "type": self.kind,
            "title": scope.text(&message.title, &replacements),
            "body": message.body.as_ref().map(|text| scope.text(text, &message.body_replace)),
            "icon": message.icon,
            "image": message.image,
            "url": message.url,
            "actions": actions,
            "actor": actor,
            "actors": actors,
            "actorCount": actor_count,
            "total": if self.collapsed { self.history.ids.len() } else { 1 },
            "toast": message.toast,
            "category": self.category,
            "group": self.group,
            "data": message.meta,
            "readAt": self.state.read.map(iso).transpose()?,
            "seenAt": self.state.seen.map(iso).transpose()?,
            "archivedAt": self.state.archived.map(iso).transpose()?,
            "snoozedUntil": self.state.snoozed.map(iso).transpose()?,
            "result": result,
            "muted": scope.mute_enabled && self.muted,
            "createdAt": iso(self.created)?,
            "revision": revision,
            "announcement": self.announcement,
            "expiresAt": self.expires.map(iso).transpose()?,
        });
        if self.flags.quiet
            || (self.announcement
                && (scope.quiet
                    || self
                        .category
                        .as_ref()
                        .is_some_and(|c| scope.quiet_categories.contains(c))))
        {
            item["quiet"] = json!(true);
        }
        if let Some(context) = &self.context {
            item["context"] = json!(context);
        }
        Ok(item)
    }
}
