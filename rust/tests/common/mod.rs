use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::sqlx::sqlite::SqliteConnectOptions;

/// An application with the notification tables on `TEST_DATABASE_URL`, or on an in-memory SQLite
/// database. Each test runs in a transaction that rolls back.
pub fn application() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            let mut connection = std::env::var("TEST_DATABASE_URL").map_or_else(
                |_| {
                    ConnectionConfig::sqlite(
                        SqliteConnectOptions::new()
                            .filename(concat!(env!("CARGO_MANIFEST_DIR"), "/notifications-tests"))
                            .in_memory(true),
                    )
                },
                ConnectionConfig::new,
            );
            connection.max_connections = 1;
            config.database.default = "notifications".into();
            config.database.add_connection("notifications", connection);
        })
        .with_migrations(inertiaui_notifications::migrations())
        .refresh_database()
        .create()
}
