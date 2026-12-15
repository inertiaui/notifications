//! Inertia Notifications for Laravel Rust: toasts, a notification center, notification
//! preferences, digests and Web Push for Inertia apps, with the same Vue and React components as
//! Inertia Notifications for Laravel PHP.
//!
//! The [`Notifications`] service provider registers the notification center, its routes, its
//! console commands and its [migrations]. The notifications live on the application's default
//! database connection, or on the one that [`CenterConfig::connection`] names: SQLite,
//! PostgreSQL, MySQL or MariaDB.
#![warn(missing_docs)]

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

pub use adapter::{
    Announcement, Inbox, InboxDelivery, InboxPage, InboxRoute, Notifications, PushDevice, Toast,
    authorize_inbox, broadcast, inertia_with_toasts, middleware, scroll, shared_inbox,
};
pub use center::*;
pub use endpoints::{router, router_at};
pub use inbox::{InboxCounts, InboxMessage};
pub use toast::{ToastAction, ToastConfig, ToastFake, ToastPosition, ToastType, translated};

use laravel::db::{self, col};

/// The migrations that create the notification tables. The [`Notifications`] provider registers
/// them, so `migrate` runs them with the application's own migrations. An application that builds
/// its center without the provider registers them itself, with
/// `.with_migrations(inertiaui_notifications::migrations())`.
///
/// The migrations create the tables on the connection that [`CenterConfig::connection`] names,
/// and the migrator records them on its own connection, as Laravel PHP does. Without the option,
/// they create the tables on the migrator's connection.
pub fn migrations() -> db::Migrations {
    notification_migrations()
}

db::migrations!(fn notification_migrations = "database/migrations");

/// The name of the connection that [`CenterConfig::connection`] sets in the application's
/// configuration, or `None` for the default connection.
pub(crate) fn connection_name() -> Option<String> {
    laravel::config().get::<CenterConfig>()?.connection.clone()
}

/// The connection of the notification tables: the one that [`CenterConfig::connection`] names, or
/// the default connection, which [`db::using_connection`] may change for the current task.
pub(crate) fn connection() -> laravel::Result<db::Connection> {
    match connection_name() {
        Some(name) => db::connection(&name),
        None => db::default_connection(),
    }
}

/// Start a query on a notification table, on the [`connection`] of the tables.
pub(crate) fn table(source: impl Into<db::Source>) -> db::Builder {
    match connection_name() {
        Some(name) => db::table(source).connection(name),
        None => db::table(source),
    }
}

/// Run `callback` in a transaction that holds the notification tables' write lock. Every write
/// transaction updates the same lock row first, so writers take turns on every database, and a
/// transaction may read rows and then write what it read. On SQLite, updating the row first also
/// takes the database's write lock up front, so two writers never deadlock upgrading a read lock.
/// The transaction rolls back when `callback` returns an error.
pub(crate) async fn write<T, E: From<laravel::Error>>(
    callback: impl AsyncFnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let mut transaction = connection()?.begin().await?;
    let result = transaction
        .scope(async move |_| {
            let locked = table("iun_locks")
                .filter(col("name").eq("writes"))
                .increment("version", 1)
                .await?;
            if locked != 1 {
                return Err(laravel::Error::msg(
                    "the notification tables have no write lock row; run the migrations",
                ));
            }
            Ok(callback().await)
        })
        .await?;
    match result {
        Ok(value) => {
            transaction.commit().await?;
            Ok(value)
        }
        Err(error) => {
            transaction.rollback().await?;
            Err(error)
        }
    }
}

/// An application with the notification tables on `TEST_DATABASE_URL`, or on an in-memory SQLite
/// database. Each test runs in a transaction that rolls back.
#[cfg(test)]
pub(crate) fn test_application() -> laravel::Application {
    use laravel::config::database::{ConnectionConfig, SqliteOptions};

    laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            let mut connection = std::env::var("TEST_DATABASE_URL").map_or_else(
                |_| ConnectionConfig::sqlite(SqliteOptions::new()),
                ConnectionConfig::new,
            );
            connection.max_connections = 1;
            config.database.default = "notifications".into();
            config.database.add_connection("notifications", connection);
        })
        .with_migrations(migrations())
        .refresh_database()
        .create()
}

/// Make a statement fail with a SQLite trigger while `callback` runs, and return whether it ran.
/// Other databases skip the callback, since the rollback it checks doesn't depend on the driver.
#[cfg(test)]
pub(crate) async fn failing_on_sqlite(trigger: &str, callback: impl AsyncFnOnce()) -> bool {
    let connection = connection().unwrap();
    if connection.driver() != db::Driver::Sqlite {
        return false;
    }
    let create =
        format!("create trigger failing {trigger} begin select raise(abort, 'failing'); end");
    connection
        .query(db::AssertSqlSafe(create))
        .statement()
        .await
        .unwrap();
    callback().await;
    connection
        .query("drop trigger failing")
        .statement()
        .await
        .unwrap();
    true
}

/// Stands in for keys, tokens and cookies in hand-written `Debug` output.
pub(crate) struct Redacted;

impl std::fmt::Debug for Redacted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[redacted]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[laravel::test(app = test_application)]
    async fn a_failed_write_rolls_back_what_it_wrote() {
        let mutes = || db::table("iun_mutes").filter(col("owner").eq("user:1"));
        let result: laravel::Result<()> = write(async || {
            db::table("iun_mutes")
                .insert(db::values! { owner: "user:1", group_key: "thread" })
                .await?;
            Err(laravel::Error::msg("the second statement failed"))
        })
        .await;
        assert!(result.is_err());
        assert!(!mutes().exists().await.unwrap());

        write(async || {
            db::table("iun_mutes")
                .insert(db::values! { owner: "user:1", group_key: "thread" })
                .await
        })
        .await
        .unwrap();
        assert!(mutes().exists().await.unwrap());
    }
}
