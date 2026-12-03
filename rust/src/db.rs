//! The database under the stores: a SQLite or PostgreSQL pool, and queries written once for both.
//!
//! Queries use `?` placeholders, which PostgreSQL receives as `$1`, `$2` and so on. SQL that differs
//! between the databases asks the connection for its [`Dialect`].
use sqlx::pool::PoolConnection;
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, Decode, Sqlite, SqliteConnection, SqlitePool, Transaction, Type};
#[cfg(feature = "database-postgres")]
use sqlx::{PgConnection, PgPool, Postgres, postgres::PgRow};

/// The database that holds the notification tables: a SQLite pool, or a PostgreSQL pool with the
/// `database-postgres` feature. The stores accept either pool, so
/// `NotificationCenter::new(pool)` takes a `SqlitePool` or a `PgPool`.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Pool {
    /// A SQLite pool.
    Sqlite(SqlitePool),
    /// A PostgreSQL pool.
    #[cfg(feature = "database-postgres")]
    Postgres(PgPool),
}

impl From<SqlitePool> for Pool {
    fn from(pool: SqlitePool) -> Self {
        Self::Sqlite(pool)
    }
}

#[cfg(feature = "database-postgres")]
impl From<PgPool> for Pool {
    fn from(pool: PgPool) -> Self {
        Self::Postgres(pool)
    }
}

/// SQLite runs one write transaction at a time, and the stores rely on it: a write transaction
/// reads, then writes what it read. On PostgreSQL, each write transaction takes this advisory lock.
#[cfg(feature = "database-postgres")]
const WRITE_LOCK: &str = "SELECT pg_advisory_xact_lock(hashtext('inertiaui-notifications'))";

impl Pool {
    /// Close the pool and wait until its connections are returned.
    pub async fn close(&self) {
        match self {
            Self::Sqlite(pool) => pool.close().await,
            #[cfg(feature = "database-postgres")]
            Self::Postgres(pool) => pool.close().await,
        }
    }

    pub(crate) fn dialect(&self) -> Dialect {
        match self {
            Self::Sqlite(_) => Dialect::Sqlite,
            #[cfg(feature = "database-postgres")]
            Self::Postgres(_) => Dialect::Postgres,
        }
    }

    pub(crate) async fn acquire(&self) -> Result<Conn, sqlx::Error> {
        Ok(match self {
            Self::Sqlite(pool) => Conn::Sqlite(pool.acquire().await?),
            #[cfg(feature = "database-postgres")]
            Self::Postgres(pool) => Conn::Postgres(pool.acquire().await?),
        })
    }

    /// Start a transaction whose reads all see the same snapshot.
    pub(crate) async fn begin_read(&self) -> Result<Conn, sqlx::Error> {
        Ok(match self {
            Self::Sqlite(pool) => Conn::SqliteTransaction(pool.begin().await?),
            #[cfg(feature = "database-postgres")]
            Self::Postgres(pool) => Conn::PostgresTransaction(
                match pool
                    .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                    .await
                {
                    Err(sqlx::Error::InvalidSavePointStatement) => pool.begin().await?,
                    result => result?,
                },
            ),
        })
    }

    /// Start a write transaction. `BEGIN IMMEDIATE` takes SQLite's write lock up front, so two
    /// writers never deadlock while upgrading a read lock. A connection that is already in a
    /// transaction, such as a test's connection under Laravel's `refresh_database`, starts a
    /// savepoint instead.
    pub(crate) async fn begin_write(&self) -> Result<Conn, sqlx::Error> {
        Ok(match self {
            Self::Sqlite(pool) => {
                Conn::SqliteTransaction(match pool.begin_with("BEGIN IMMEDIATE").await {
                    Err(sqlx::Error::InvalidSavePointStatement) => pool.begin().await?,
                    result => result?,
                })
            }
            #[cfg(feature = "database-postgres")]
            Self::Postgres(pool) => {
                let mut transaction = pool.begin().await?;
                sqlx::query(WRITE_LOCK).execute(&mut *transaction).await?;
                Conn::PostgresTransaction(transaction)
            }
        })
    }
}

/// A connection of the pool, inside a transaction or not.
pub(crate) enum Conn {
    Sqlite(PoolConnection<Sqlite>),
    SqliteTransaction(Transaction<'static, Sqlite>),
    #[cfg(feature = "database-postgres")]
    Postgres(PoolConnection<Postgres>),
    #[cfg(feature = "database-postgres")]
    PostgresTransaction(Transaction<'static, Postgres>),
}

impl Conn {
    pub(crate) fn dialect(&self) -> Dialect {
        match self {
            Self::Sqlite(_) | Self::SqliteTransaction(_) => Dialect::Sqlite,
            #[cfg(feature = "database-postgres")]
            Self::Postgres(_) | Self::PostgresTransaction(_) => Dialect::Postgres,
        }
    }

    /// Commit the transaction. A connection outside a transaction has nothing to commit.
    pub(crate) async fn commit(self) -> Result<(), sqlx::Error> {
        match self {
            Self::SqliteTransaction(transaction) => transaction.commit().await,
            #[cfg(feature = "database-postgres")]
            Self::PostgresTransaction(transaction) => transaction.commit().await,
            _ => Ok(()),
        }
    }

    /// Run statements without parameters, such as a schema.
    pub(crate) async fn execute_script(&mut self, sql: &'static str) -> Result<(), sqlx::Error> {
        let script = sqlx::raw_sql(sql);
        match self {
            Self::Sqlite(conn) => script.execute(&mut **conn).await.map(drop),
            Self::SqliteTransaction(transaction) => {
                script.execute(&mut **transaction).await.map(drop)
            }
            #[cfg(feature = "database-postgres")]
            Self::Postgres(conn) => script.execute(&mut **conn).await.map(drop),
            #[cfg(feature = "database-postgres")]
            Self::PostgresTransaction(transaction) => {
                script.execute(&mut **transaction).await.map(drop)
            }
        }
    }
}

/// Where a query runs: a pool, or one connection.
pub(crate) enum Exec<'c> {
    SqlitePool(&'c SqlitePool),
    Sqlite(&'c mut SqliteConnection),
    #[cfg(feature = "database-postgres")]
    PostgresPool(&'c PgPool),
    #[cfg(feature = "database-postgres")]
    Postgres(&'c mut PgConnection),
}

impl<'c> From<&'c Pool> for Exec<'c> {
    fn from(pool: &'c Pool) -> Self {
        match pool {
            Pool::Sqlite(pool) => Self::SqlitePool(pool),
            #[cfg(feature = "database-postgres")]
            Pool::Postgres(pool) => Self::PostgresPool(pool),
        }
    }
}

impl<'c> From<&'c mut Conn> for Exec<'c> {
    fn from(conn: &'c mut Conn) -> Self {
        match conn {
            Conn::Sqlite(conn) => Self::Sqlite(conn),
            Conn::SqliteTransaction(transaction) => Self::Sqlite(transaction),
            #[cfg(feature = "database-postgres")]
            Conn::Postgres(conn) => Self::Postgres(conn),
            #[cfg(feature = "database-postgres")]
            Conn::PostgresTransaction(transaction) => Self::Postgres(transaction),
        }
    }
}

/// The SQL of the database a query runs on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Dialect {
    Sqlite,
    #[cfg(feature = "database-postgres")]
    Postgres,
}

impl Dialect {
    /// Return `sqlite` on SQLite and `postgres` on PostgreSQL.
    #[cfg_attr(not(feature = "database-postgres"), allow(unused_variables))]
    pub(crate) fn pick<T>(self, sqlite: T, postgres: T) -> T {
        match self {
            Self::Sqlite => sqlite,
            #[cfg(feature = "database-postgres")]
            Self::Postgres => postgres,
        }
    }

    /// A subquery of the strings in a JSON array bound as text, in a column named `value`.
    pub(crate) fn json_strings(self) -> &'static str {
        self.pick(
            "SELECT value FROM json_each(?)",
            "SELECT value FROM jsonb_array_elements_text(CAST(? AS jsonb))",
        )
    }

    /// The database clock in Unix milliseconds. Leases use it, so the clocks of the application
    /// servers don't matter.
    pub(crate) fn now_millis(self) -> &'static str {
        self.pick(
            "unixepoch('subsec')*1000",
            "CAST(EXTRACT(EPOCH FROM clock_timestamp())*1000 AS BIGINT)",
        )
    }
}

/// A statement and its parameters, with a `?` for each parameter.
#[derive(Debug)]
pub(crate) struct Query {
    sql: String,
    args: Vec<Arg>,
}

pub(crate) fn query(sql: &str) -> Query {
    Query {
        sql: sql.to_owned(),
        args: Vec::new(),
    }
}

impl Query {
    pub(crate) fn bind(mut self, value: impl Into<Arg>) -> Self {
        self.args.push(value.into());
        self
    }

    pub(crate) fn push(&mut self, sql: &str) -> &mut Self {
        self.sql.push_str(sql);
        self
    }

    pub(crate) fn push_bind(&mut self, value: impl Into<Arg>) -> &mut Self {
        self.push_bound("?", value)
    }

    /// Append SQL with one `?`, such as [`Dialect::json_strings`], and bind its value.
    pub(crate) fn push_bound(&mut self, sql: &str, value: impl Into<Arg>) -> &mut Self {
        self.sql.push_str(sql);
        self.args.push(value.into());
        self
    }

    fn sqlite(self) -> sqlx::query::Query<'static, Sqlite, sqlx::sqlite::SqliteArguments> {
        self.args.into_iter().fold(
            sqlx::query(AssertSqlSafe(self.sql)),
            |query, arg| match arg {
                Arg::Int(value) => query.bind(value),
                Arg::Text(value) => query.bind(value),
                Arg::Bool(value) => query.bind(value),
                Arg::Bytes(value) => query.bind(value),
            },
        )
    }

    #[cfg(feature = "database-postgres")]
    fn postgres(self) -> sqlx::query::Query<'static, Postgres, sqlx::postgres::PgArguments> {
        self.args.into_iter().fold(
            sqlx::query(AssertSqlSafe(numbered(&self.sql))),
            |query, arg| match arg {
                Arg::Int(value) => query.bind(value),
                Arg::Text(value) => query.bind(value),
                Arg::Bool(value) => query.bind(value),
                Arg::Bytes(value) => query.bind(value),
            },
        )
    }

    /// Run the statement and return how many rows it changed.
    pub(crate) async fn execute<'c>(self, exec: impl Into<Exec<'c>>) -> Result<u64, sqlx::Error> {
        Ok(match exec.into() {
            Exec::SqlitePool(pool) => self.sqlite().execute(pool).await?.rows_affected(),
            Exec::Sqlite(conn) => self.sqlite().execute(conn).await?.rows_affected(),
            #[cfg(feature = "database-postgres")]
            Exec::PostgresPool(pool) => self.postgres().execute(pool).await?.rows_affected(),
            #[cfg(feature = "database-postgres")]
            Exec::Postgres(conn) => self.postgres().execute(conn).await?.rows_affected(),
        })
    }

    pub(crate) async fn fetch_all<'c>(
        self,
        exec: impl Into<Exec<'c>>,
    ) -> Result<Vec<Row>, sqlx::Error> {
        fn rows<R>(rows: Vec<R>, row: fn(R) -> Row) -> Vec<Row> {
            rows.into_iter().map(row).collect()
        }
        Ok(match exec.into() {
            Exec::SqlitePool(pool) => rows(self.sqlite().fetch_all(pool).await?, Row::Sqlite),
            Exec::Sqlite(conn) => rows(self.sqlite().fetch_all(conn).await?, Row::Sqlite),
            #[cfg(feature = "database-postgres")]
            Exec::PostgresPool(pool) => rows(self.postgres().fetch_all(pool).await?, Row::Postgres),
            #[cfg(feature = "database-postgres")]
            Exec::Postgres(conn) => rows(self.postgres().fetch_all(conn).await?, Row::Postgres),
        })
    }

    pub(crate) async fn fetch_optional<'c>(
        self,
        exec: impl Into<Exec<'c>>,
    ) -> Result<Option<Row>, sqlx::Error> {
        Ok(match exec.into() {
            Exec::SqlitePool(pool) => self.sqlite().fetch_optional(pool).await?.map(Row::Sqlite),
            Exec::Sqlite(conn) => self.sqlite().fetch_optional(conn).await?.map(Row::Sqlite),
            #[cfg(feature = "database-postgres")]
            Exec::PostgresPool(pool) => self
                .postgres()
                .fetch_optional(pool)
                .await?
                .map(Row::Postgres),
            #[cfg(feature = "database-postgres")]
            Exec::Postgres(conn) => self
                .postgres()
                .fetch_optional(conn)
                .await?
                .map(Row::Postgres),
        })
    }

    pub(crate) async fn fetch_one<'c>(self, exec: impl Into<Exec<'c>>) -> Result<Row, sqlx::Error> {
        self.fetch_optional(exec)
            .await?
            .ok_or(sqlx::Error::RowNotFound)
    }

    /// Return the first column of the only row.
    pub(crate) async fn fetch_scalar<'c, T: for<'r> Column<'r>>(
        self,
        exec: impl Into<Exec<'c>>,
    ) -> Result<T, sqlx::Error> {
        self.fetch_one(exec).await?.first()
    }

    /// Return the first column of the row, or `None` without a row.
    pub(crate) async fn fetch_optional_scalar<'c, T: for<'r> Column<'r>>(
        self,
        exec: impl Into<Exec<'c>>,
    ) -> Result<Option<T>, sqlx::Error> {
        self.fetch_optional(exec)
            .await?
            .map(|row| row.first())
            .transpose()
    }
}

/// Number the `?` placeholders as PostgreSQL's `$1`, `$2` and so on. The crate's SQL has no `?`
/// elsewhere, such as in a string literal or a JSON operator.
#[cfg(feature = "database-postgres")]
fn numbered(sql: &str) -> String {
    use std::fmt::Write as _;
    let mut numbered = String::with_capacity(sql.len() + 16);
    for (index, part) in sql.split('?').enumerate() {
        if index > 0 {
            write!(numbered, "${index}").expect("writing to a String is infallible");
        }
        numbered.push_str(part);
    }
    numbered
}

/// A new database for a test: an in-memory SQLite database, or a new schema in the PostgreSQL
/// database of `INERTIAUI_NOTIFICATIONS_POSTGRES_URL` with the `database-postgres` feature.
#[cfg(test)]
pub(crate) async fn test_pool() -> Pool {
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

/// A query parameter.
#[derive(Debug)]
pub(crate) enum Arg {
    Int(Option<i64>),
    Text(Option<String>),
    Bool(Option<bool>),
    Bytes(Option<Vec<u8>>),
}

macro_rules! args {
    ($($type:ty => |$value:ident| $arg:expr),* $(,)?) => {
        $(impl From<$type> for Arg {
            fn from($value: $type) -> Self {
                $arg
            }
        })*
    };
}

args! {
    i64 => |value| Self::Int(Some(value)),
    Option<i64> => |value| Self::Int(value),
    u32 => |value| Self::Int(Some(value.into())),
    bool => |value| Self::Bool(Some(value)),
    &str => |value| Self::Text(Some(value.to_owned())),
    String => |value| Self::Text(Some(value)),
    &String => |value| Self::Text(Some(value.clone())),
    Option<&str> => |value| Self::Text(value.map(str::to_owned)),
    Option<String> => |value| Self::Text(value),
    &Option<String> => |value| Self::Text(value.clone()),
    Option<&String> => |value| Self::Text(value.cloned()),
    Vec<u8> => |value| Self::Bytes(Some(value)),
}

/// A row of either database.
pub(crate) enum Row {
    Sqlite(SqliteRow),
    #[cfg(feature = "database-postgres")]
    Postgres(PgRow),
}

impl Row {
    pub(crate) fn try_get<'r, T: Column<'r>>(&'r self, column: &str) -> Result<T, sqlx::Error> {
        match self {
            Self::Sqlite(row) => sqlx::Row::try_get(row, column),
            #[cfg(feature = "database-postgres")]
            Self::Postgres(row) => sqlx::Row::try_get(row, column),
        }
    }

    fn first<T: for<'r> Column<'r>>(&self) -> Result<T, sqlx::Error> {
        match self {
            Self::Sqlite(row) => sqlx::Row::try_get(row, 0),
            #[cfg(feature = "database-postgres")]
            Self::Postgres(row) => sqlx::Row::try_get(row, 0),
        }
    }
}

/// A Rust type that each enabled database decodes a column into.
pub(crate) trait Column<'r>: Decode<'r, Sqlite> + Type<Sqlite> + PostgresColumn<'r> {}

impl<'r, T: Decode<'r, Sqlite> + Type<Sqlite> + PostgresColumn<'r>> Column<'r> for T {}

#[cfg(feature = "database-postgres")]
pub(crate) trait PostgresColumn<'r>: Decode<'r, Postgres> + Type<Postgres> {}

#[cfg(feature = "database-postgres")]
impl<'r, T: Decode<'r, Postgres> + Type<Postgres>> PostgresColumn<'r> for T {}

#[cfg(not(feature = "database-postgres"))]
pub(crate) trait PostgresColumn<'r> {}

#[cfg(not(feature = "database-postgres"))]
impl<T> PostgresColumn<'_> for T {}
