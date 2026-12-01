use inertia_notifications::NotificationCenter;
use inertia_notifications::announcement::Announcement as CoreAnnouncement;
use inertia_notifications::toast::ToastError;
use laravel::time::Timestamp;

use crate::{InboxMessage, ToastAction};

/// An announcement published through the current Laravel application's notification center.
#[derive(Clone, Debug)]
pub struct Announcement(CoreAnnouncement);

impl Announcement {
    pub fn new(title: impl Into<String>) -> Self {
        InboxMessage::new(title).into()
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.0.message = self.0.message.body(body);
        self
    }

    pub fn try_action(mut self, action: ToastAction) -> Result<Self, ToastError> {
        self.0.message = self.0.message.try_action(action)?;
        Ok(self)
    }

    pub fn context(mut self, context: impl Into<String>) -> Self {
        self.0.message = self.0.message.context(context);
        self
    }

    pub fn audience(mut self, audience: impl Into<String>) -> Self {
        self.0 = self.0.audience(audience);
        self
    }

    pub fn expires_at(mut self, at: Timestamp) -> Self {
        self.0 = self.0.expires_at(at.as_second());
        self
    }

    /// Store the announcement and broadcast its ID when enabled in the application.
    pub async fn publish(&self) -> laravel::Result<String> {
        let center = laravel::resolve::<NotificationCenter>().await?;
        Ok(center.publish_announcement(&self.0).await?)
    }
}

impl From<InboxMessage> for Announcement {
    fn from(message: InboxMessage) -> Self {
        Self(CoreAnnouncement::new(message))
    }
}
