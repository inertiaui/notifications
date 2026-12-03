//! Core library for Inertia Notifications for Laravel Rust.
#![warn(missing_docs)]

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

pub use center::*;
pub use endpoints::{router, router_at};
pub use inbox::{InboxCounts, InboxMessage};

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
