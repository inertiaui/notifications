use std::collections::BTreeSet;
use std::sync::Arc;

use indexmap::IndexMap;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub type Replacements = Map<String, Value>;

/// Counts and latest activity visible in a recipient's inbox.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxCounts {
    pub unread: u64,
    pub unseen: u64,
    /// Unread notifications per category. Categories with no unread items are omitted.
    pub categories: IndexMap<String, u64>,
    /// Creation time of the newest visible item.
    pub latest: Option<Timestamp>,
    /// All visible item IDs tied at `latest`.
    pub latest_ids: Vec<String>,
    pub revision: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
}

/// The application resolves the owner, context and audience memberships from its authenticated request.
#[derive(Clone)]
pub struct InboxScope {
    pub owner: String,
    pub context: Option<String>,
    pub audiences: Vec<String>,
    pub disabled_categories: Vec<String>,
    pub quiet_categories: Vec<String>,
    /// Silence uncategorized announcements too, for example during an account-wide pause.
    pub quiet: bool,
    pub mute_enabled: bool,
    pub translate: Arc<dyn Fn(&str) -> String + Send + Sync>,
}

impl InboxScope {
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

#[derive(Clone, Debug)]
pub struct ListOptions {
    pub filter: String,
    pub category: Option<String>,
    pub cursor: Option<String>,
    pub per_page: u32,
    pub tab_category: Option<String>,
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
    #[serde(rename = "data")]
    pub items: Vec<Value>,
    #[serde(rename = "prev_cursor")]
    pub previous_cursor: Option<String>,
    pub next_cursor: Option<String>,
    #[serde(skip)]
    pub current_cursor: Option<String>,
    #[serde(skip)]
    pub counts: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mutation {
    Read,
    Unread,
    Seen,
    Archive,
    Unarchive,
    Snooze(i64),
    Unsnooze,
    Delete,
    Mute,
    Unmute,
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Actor {
    pub key: Option<String>,
    pub name: Option<String>,
    pub avatar: Option<String>,
}

impl Actor {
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
    pub title: String,
    pub title_replace: Replacements,
    pub body: Option<String>,
    pub body_replace: Replacements,
    pub icon: Option<String>,
    pub image: Option<String>,
    pub url: Option<String>,
    pub actions: Vec<Value>,
    pub actor: Option<Actor>,
    pub category: Option<String>,
    pub group: Option<String>,
    pub context: Option<String>,
    pub toast: Option<String>,
    pub meta: Replacements,
    pub key: Option<String>,
    pub once: Option<String>,
    pub collapse_minutes: Option<u32>,
    pub mention: bool,
    pub push: bool,
    pub read_within: Option<u32>,
    pub waiting_channels: Vec<String>,
}

impl InboxMessage {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }
    /// Substitute a title placeholder when the inbox is read in the recipient's locale.
    pub fn title_param(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.title_replace.insert(name.into(), value.into());
        self
    }

    pub fn body_param(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.body_replace.insert(name.into(), value.into());
        self
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }
    pub fn image(mut self, image: impl Into<String>) -> Self {
        self.image = Some(image.into());
        self
    }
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

    pub fn action(mut self, action: impl Into<Value>) -> Self {
        self.actions.push(action.into());
        self
    }
    pub fn actor(mut self, actor: Actor) -> Self {
        self.actor = Some(actor);
        self
    }
    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }
    pub fn context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }
    pub fn toast(mut self, kind: impl Into<String>) -> Self {
        self.toast = Some(kind.into());
        self
    }
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
    pub fn once(mut self, key: impl Into<String>) -> Self {
        self.once = Some(key.into());
        self
    }
    pub fn collapse(mut self, minutes: u32) -> Self {
        self.collapse_minutes = Some(minutes);
        self
    }
    pub fn push(mut self) -> Self {
        self.push = true;
        self
    }
    pub fn mention(mut self) -> Self {
        self.mention = true;
        self
    }
    pub fn with(mut self, data: Replacements) -> Self {
        self.meta.extend(data);
        self
    }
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

#[derive(Clone, Copy, Debug, Default)]
pub struct DeliveryFlags {
    pub quiet: bool,
    pub throttled: bool,
}

#[derive(Debug)]
pub struct RecordOutcome {
    pub item: Value,
    pub changed: bool,
    pub throttled: bool,
}

#[derive(Debug)]
pub struct StoredDelivery {
    pub row_id: String,
    pub superseded: bool,
    pub read: bool,
    pub archived: bool,
    pub quiet: bool,
    pub throttled: bool,
    pub message: InboxMessage,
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

#[derive(Default)]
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
