use inertiaui_notifications_core::NotificationCenter;
use inertiaui_notifications_core::announcement::Announcement as CoreAnnouncement;
use inertiaui_notifications_core::toast::ToastError;
use laravel::time::Timestamp;

use crate::{InboxMessage, ToastAction};

/// An announcement published through the current Laravel application's notification center.
#[derive(Clone, Debug)]
pub struct Announcement(CoreAnnouncement);

impl Announcement {
    /// Create an announcement for every recipient with this title or translation key.
    pub fn new(title: impl Into<String>) -> Self {
        InboxMessage::new(title).into()
    }

    /// Set the text below the title, or its translation key.
    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.0.message = self.0.message.body(body);
        self
    }

    /// Validate an action button and add it. An action with a result makes `publish` fail.
    pub fn try_action(mut self, action: ToastAction) -> Result<Self, ToastError> {
        self.0.message = self.0.message.try_action(action)?;
        Ok(self)
    }

    /// Show the announcement only in this team or tenant context.
    #[must_use]
    pub fn context(mut self, context: impl Into<String>) -> Self {
        self.0.message = self.0.message.context(context);
        self
    }

    /// Show the announcement only to recipients whose route includes this audience.
    #[must_use]
    pub fn audience(mut self, audience: impl Into<String>) -> Self {
        self.0 = self.0.audience(audience);
        self
    }

    /// Hide the announcement from every inbox at this time.
    #[must_use]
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
