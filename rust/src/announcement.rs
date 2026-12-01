use crate::{
    inbox::{History, InboxMessage, invalid, iso},
    store::InboxStore,
};
use jiff::Timestamp;
use uuid::Uuid;

/// A single published row with independent state for each eligible recipient.
/// Supply audience memberships on InboxScope on every request to reflect changes immediately.
#[derive(Clone, Debug)]
pub struct Announcement {
    pub message: InboxMessage,
    pub audience: Option<String>,
    pub expires_at: Option<i64>,
}

impl Announcement {
    pub fn new(message: InboxMessage) -> Self {
        Self {
            message,
            audience: None,
            expires_at: None,
        }
    }
    pub fn audience(mut self, audience: impl Into<String>) -> Self {
        self.audience = Some(audience.into());
        self
    }
    pub fn expires_at(mut self, at: i64) -> Self {
        self.expires_at = Some(at);
        self
    }
    pub async fn publish(&self, store: &InboxStore) -> Result<String, sqlx::Error> {
        if self.message.actions.iter().any(|a| !a["result"].is_null()) {
            return Err(invalid("announcement actions cannot have a result"));
        }
        self.expires_at.map(iso).transpose()?;
        let id = Uuid::new_v4().to_string();
        let encoded =
            serde_json::to_string(&self.message).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
        let history = serde_json::to_string(&History::default())
            .map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
        sqlx::query(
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
