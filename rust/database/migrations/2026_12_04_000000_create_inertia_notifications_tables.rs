use laravel::db::{self, Connection, Driver, Transaction};

// The tables go on the connection of the center's `connection` option, or on the migrator's, in a
// transaction of their own. The migrator records the migration on its own connection once they
// commit, as Laravel PHP's migrator does. A savepoint in the migrator's transaction would not do
// on MySQL and MariaDB, where the first `create table` ends it.
pub async fn migrate(connection: &Connection) -> laravel::Result<()> {
    let connection = match crate::connection_name() {
        Some(name) => db::connection(&name)?,
        None => connection.clone(),
    };
    connection.transaction(async |tx| create(tx).await).await
}

async fn create(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("iun_items", |table| {
            table.big_increments("pk");
            table.string("id");
            // NULL for announcements, which every recipient of their audience reads.
            table.string("owner").nullable();
            table.string("kind");
            table.string("category").nullable();
            table.string("group_key").nullable();
            table.string("context").nullable();
            table.string("unique_key").nullable();
            table.json("message");
            table.json("history");
            table.boolean("keyed").default(false);
            table.big_integer("collapses_until").nullable();
            table.boolean("quiet").default(false);
            table.boolean("throttled").default(false);
            table.big_integer("created");
            table.string("audience").nullable();
            table.big_integer("expires").nullable();
            table.unique(["owner", "id"]);
            table.unique(["owner", "unique_key"]);
            table.index(["owner", "created", "id"]);
            table.index(["owner", "group_key", "context", "collapses_until"]);
        })
        .await?;

    // MySQL and MariaDB have no partial indexes. Announcement IDs are UUIDs the crate generates.
    if matches!(tx.driver(), Driver::Postgres | Driver::Sqlite) {
        tx.query("create unique index iun_public_id on iun_items (id) where owner is null")
            .statement()
            .await?;
    }

    tx.schema()
        .create("iun_state", |table| {
            table
                .foreign_id("item")
                .references("iun_items")
                .column("pk")
                .cascade_on_delete();
            table.string("owner");
            table.big_integer("read_at").nullable();
            table.big_integer("seen_at").nullable();
            table.big_integer("archived_at").nullable();
            table.big_integer("snoozed_until").nullable();
            table.json("result").nullable();
            table.big_integer("dismissed_at").nullable();
            table.primary(["item", "owner"]);
        })
        .await?;

    tx.schema()
        .create("iun_delivery_ids", |table| {
            table.string("owner");
            table.string("delivery");
            table
                .foreign_id("item")
                .references("iun_items")
                .column("pk")
                .cascade_on_delete();
            table.primary(["owner", "delivery"]);
            table.index(["item"]);
        })
        .await?;

    tx.schema()
        .create("iun_mutes", |table| {
            table.string("owner");
            table.string("group_key");
            table.primary(["owner", "group_key"]);
        })
        .await?;

    tx.schema()
        .create("iun_throttles", |table| {
            table.string("owner");
            table.string("category");
            table.big_integer("hits");
            table.big_integer("expires");
            table.primary(["owner", "category"]);
        })
        .await?;

    tx.schema()
        .create("inertia_notification_preferences", |table| {
            table.string("owner").primary();
            table.json("settings");
        })
        .await?;

    tx.schema()
        .create("inertia_notification_digests", |table| {
            table.id();
            table.string("owner");
            table.string("notification_id");
            table.string("kind");
            table.string("category");
            table.string("channel");
            table.json("data");
            table.boolean("unless_read");
            table.boolean("in_inbox");
            table.big_integer("digest_at");
            table.big_integer("send_at");
            table.big_integer("created_at");
            table.string("lease").nullable();
            table.big_integer("lease_until").nullable();
            // The default name is longer than the 64 characters MySQL allows.
            table
                .unique(["owner", "notification_id", "channel"])
                .name("inertia_notification_digests_delivery_unique");
            table.index(["send_at", "owner", "channel"]);
        })
        .await?;

    tx.schema()
        .create("inertiaui_push_devices", |table| {
            table.id();
            table.string("owner");
            table.string("endpoint_hash").unique();
            table.text("endpoint");
            table.binary("p256dh");
            table.binary("auth");
            table.big_integer("expires_at").nullable();
            table.text("user_agent").nullable();
            table.string("vapid_key");
            table.big_integer("updated_at");
            table.big_integer("revision").default(0);
            table.index(["owner", "updated_at", "id"]);
        })
        .await?;

    tx.schema()
        .create("inertiaui_push_jobs", |table| {
            table.id();
            table.string("owner");
            table.string("delivery_id");
            table.text("payload").nullable();
            table.big_integer("due_at");
            table.big_integer("lease_until").default(0);
            table.big_integer("attempts").default(0);
            table.unique(["owner", "delivery_id"]);
            table.index(["due_at", "lease_until"]);
            table
                .foreign(["owner", "delivery_id"])
                .references("iun_delivery_ids", ["owner", "delivery"])
                .cascade_on_delete();
        })
        .await?;

    // Each write transaction updates this row first, so writers take turns on every database.
    tx.schema()
        .create("iun_locks", |table| {
            table.string("name").primary();
            table.big_integer("version");
        })
        .await?;
    db::query!(tx, "insert into iun_locks (name, version) values ('writes', 0)")
        .insert()
        .await?;

    Ok(())
}
