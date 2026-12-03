//! Inertia Notifications for Laravel Rust: toasts, a notification center, notification
//! preferences, digests and Web Push for Inertia apps, with the same Vue and React components as
//! Inertia Notifications for Laravel PHP.
//!
//! The default `laravel` feature registers the Laravel service provider, the Inertia middleware and
//! the inbox notification channel. Without it, the crate serves the notification center from a
//! plain axum app.
#![warn(missing_docs)]

#[cfg(feature = "laravel")]
mod adapter;
pub mod announcement;
mod center;
mod delivery;
pub mod digest;
mod endpoints;
pub mod inbox;
/// Notification preferences: categories, channels, digest frequencies, notification hours and
/// pauses, stored per recipient.
pub mod preferences;
pub mod push;
pub mod store;
pub mod toast;

#[cfg(feature = "laravel")]
pub use adapter::{
    Announcement, Inbox, InboxDelivery, InboxPage, InboxRoute, Notifications, PushDevice, Toast,
    authorize_inbox, broadcast, inertia_with_toasts, middleware, scroll, shared_inbox,
};
pub use center::*;
pub use endpoints::{router, router_at};
pub use inbox::{InboxCounts, InboxMessage};
pub use toast::{ToastAction, ToastConfig, ToastFake, ToastPosition, ToastType, translated};

/// Starts a write transaction. `BEGIN IMMEDIATE` takes SQLite's write lock up front, so two
/// writers never deadlock while upgrading a read lock. A connection that is already in a
/// transaction, such as a test's connection under Laravel's `refresh_database`, starts a savepoint
/// instead.
pub(crate) async fn begin_write(
    pool: &sqlx::SqlitePool,
) -> Result<sqlx::Transaction<'static, sqlx::Sqlite>, sqlx::Error> {
    match pool.begin_with("BEGIN IMMEDIATE").await {
        Err(sqlx::Error::InvalidSavePointStatement) => pool.begin().await,
        result => result,
    }
}

/// Stands in for keys, tokens and cookies in hand-written `Debug` output.
pub(crate) struct Redacted;

impl std::fmt::Debug for Redacted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[redacted]")
    }
}
