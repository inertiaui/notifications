//! Announcements: one stored message shown to every recipient in its audience.
use crate::{
    db::query,
    inbox::{History, InboxMessage, invalid, iso},
    store::InboxStore,
};
use jiff::Timestamp;
use uuid::Uuid;

/// A single published row with independent state for each eligible recipient.
/// Supply audience memberships on InboxScope on every request to reflect changes immediately.
#[derive(Clone, Debug)]
pub struct Announcement {
    /// The content shown in each recipient's inbox.
    pub message: InboxMessage,
    /// The audience a recipient must list in `InboxScope::audiences`, or `None` for every recipient.
    pub audience: Option<String>,
    /// Unix time in seconds from which the announcement is hidden and may be pruned, or `None`
    /// to keep it.
    pub expires_at: Option<i64>,
}

impl Announcement {
    /// Create an announcement for every recipient, without an expiry.
    pub fn new(message: InboxMessage) -> Self {
        Self {
            message,
            audience: None,
            expires_at: None,
        }
    }
    /// Show the announcement only to recipients in this audience.
    #[must_use]
    pub fn audience(mut self, audience: impl Into<String>) -> Self {
        self.audience = Some(audience.into());
        self
    }
    /// Hide the announcement from the given Unix time, in seconds.
    #[must_use]
    pub fn expires_at(mut self, at: i64) -> Self {
        self.expires_at = Some(at);
        self
    }
    /// Store the announcement and return its new UUID, without broadcasting it.
    /// Fails when an action has a result, the message uses an option that only applies when
    /// sending to one recipient (`key`, `once`, `collapse`, `mention`, `push` or
    /// `unless_read_within`), or the expiry is not a valid timestamp.
    pub async fn publish(&self, store: &InboxStore) -> Result<String, sqlx::Error> {
        if self.message.actions.iter().any(|a| !a["result"].is_null()) {
            return Err(invalid("announcement actions cannot have a result"));
        }
        let message = &self.message;
        if message.key.is_some()
            || message.once.is_some()
            || message.collapse_minutes.is_some()
            || message.mention
            || message.push
            || message.read_within.is_some()
            || !message.waiting_channels.is_empty()
        {
            return Err(invalid(
                "announcements cannot use key, once, collapse, mention, push or unless_read_within",
            ));
        }
        self.expires_at.map(iso).transpose()?;
        let id = Uuid::new_v4().to_string();
        let encoded =
            serde_json::to_string(&self.message).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
        let history = serde_json::to_string(&History::default())
            .map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
        query(
            " INSERT INTO iun_items(id, kind, category, context, message, history, created,
             audience, expires) VALUES(?,'announcement',?,?,?,?,?,?,?)",
        )
        .bind(&id)
        .bind(&self.message.category)
        .bind(&self.message.context)
        .bind(encoded)
        .bind(history)
        .bind(Timestamp::now().as_second())
        .bind(&self.audience)
        .bind(self.expires_at)
        .execute(&store.pool)
        .await?;
        Ok(id)
    }
}
