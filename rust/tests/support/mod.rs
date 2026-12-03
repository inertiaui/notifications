//! The database each test runs on: a new in-memory SQLite database, or a new schema in the
//! PostgreSQL database of `INERTIAUI_NOTIFICATIONS_POSTGRES_URL` with the `database-postgres`
//! feature.
#![allow(dead_code)]

use inertiaui_notifications::Pool;
use sqlx::AssertSqlSafe;

pub async fn pool() -> Pool {
    #[cfg(feature = "database-postgres")]
    if let Ok(url) = std::env::var("INERTIAUI_NOTIFICATIONS_POSTGRES_URL") {
        use sqlx::{ConnectOptions as _, Connection as _, postgres::PgConnectOptions};
        let options: PgConnectOptions = url.parse().unwrap();
        let schema = format!("test_{}", uuid::Uuid::new_v4().simple());
        let mut connection = options.connect().await.unwrap();
        sqlx::raw_sql(AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
            .execute(&mut connection)
            .await
            .unwrap();
        connection.close().await.unwrap();
        return sqlx::postgres::PgPoolOptions::new()
            .max_connections(4)
            .connect_with(options.options([("search_path", schema)]))
            .await
            .unwrap()
            .into();
    }
    sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap()
        .into()
}

/// Run a statement without parameters on either database.
pub async fn execute(pool: &Pool, sql: &str) {
    let sql = AssertSqlSafe(sql.to_owned());
    match pool {
        Pool::Sqlite(pool) => drop(sqlx::query(sql).execute(pool).await.unwrap()),
        #[cfg(feature = "database-postgres")]
        Pool::Postgres(pool) => drop(sqlx::query(sql).execute(pool).await.unwrap()),
        _ => unreachable!("every pool of the enabled features is handled"),
    }
}

/// Return the first column of each row as a string.
pub async fn strings(pool: &Pool, sql: &str) -> Vec<String> {
    let sql = AssertSqlSafe(sql.to_owned());
    match pool {
        Pool::Sqlite(pool) => sqlx::query_scalar(sql).fetch_all(pool).await.unwrap(),
        #[cfg(feature = "database-postgres")]
        Pool::Postgres(pool) => sqlx::query_scalar(sql).fetch_all(pool).await.unwrap(),
        _ => unreachable!("every pool of the enabled features is handled"),
    }
}
