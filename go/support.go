package notifications

import (
	"context"
	"encoding/json/v2"
	"errors"
	"maps"
	"slices"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/schema"
)

// field is a key and its value in an ordered JSON object.
type field struct {
	key   string
	value any
}

// ordered is a JSON object that keeps its keys in order, as Laravel PHP's arrays do.
type ordered []field

// MarshalJSON writes the fields in order.
func (o ordered) MarshalJSON() ([]byte, error) {
	out := []byte{'{'}
	for i, f := range o {
		if i > 0 {
			out = append(out, ',')
		}
		key, err := json.Marshal(f.key)
		if err != nil {
			return nil, err
		}
		value, err := marshal(f.value)
		if err != nil {
			return nil, err
		}
		out = append(append(append(out, key...), ':'), value...)
	}

	return append(out, '}'), nil
}

// marshal encodes a value as JSON with sorted map keys, which keeps stored rows and responses
// stable.
func marshal(value any) ([]byte, error) {
	return json.Marshal(value, json.Deterministic(true))
}

// sortedKeys returns the keys of m in order.
func sortedKeys[V any](m map[string]V) []string {
	return slices.Sorted(maps.Keys(m))
}

// iso formats a time as Laravel PHP does, such as 2026-11-15T10:00:00+00:00.
func iso(t time.Time) string {
	return t.UTC().Format("2006-01-02T15:04:05-07:00")
}

// isoOf formats Unix seconds with iso, or returns nil for nil.
func isoOf(seconds *int64) any {
	if seconds == nil {
		return nil
	}

	return iso(time.Unix(*seconds, 0))
}

// invalidError is input that the notification center refuses, which its endpoints answer with
// 422 Unprocessable Content.
type invalidError struct {
	field, message string
}

func (e *invalidError) Error() string { return e.message }

func invalidField(field, message string) error {
	return &invalidError{field: field, message: message}
}

// errNoLockRow is returned when the write lock row is missing, as before the migrations ran.
var errNoLockRow = errors.New("notifications: the notification tables have no write lock row: run the migrations")

// tables returns ctx bound to the connection of the notification tables, for the package's own
// queries and transactions: Config.Connection, or ctx's own connection when it's empty. A
// transaction that ctx carries on that connection, such as write's, goes on. Pass the returned
// context only to queries of the package's tables, so the code the package calls back into, such
// as the user model, keeps ctx's connection. A context without the application, such as the one
// laraveltest.RefreshDatabase migrates with, stays as it is.
func tables(ctx context.Context) context.Context {
	c, ok := lookupCenter(ctx)
	if !ok || c.config.Connection == "" {
		return ctx
	}

	return db.From(db.Connection(ctx, c.config.Connection)).Within(ctx).Context(ctx)
}

// writeValue runs fn in a transaction on the connection of the notification tables that holds
// their write lock. Every write transaction updates the same lock row first, so writers take
// turns on every database, and a transaction may read rows and then write what it read. On
// SQLite, it also takes the database's write lock up front, so two writers never deadlock
// upgrading a read lock. fn's context is bound to that transaction, so fn runs the package's
// queries only, and calls back into no code of the application.
func writeValue[T any](ctx context.Context, fn func(ctx context.Context) (T, error)) (T, error) {
	return db.TransactionValue(tables(ctx), func(ctx context.Context) (T, error) {
		var zero T
		locked, err := db.Table("iun_locks").WhereEq("name", "writes").Increment(ctx, "version", 1)
		if err != nil {
			return zero, err
		}
		if locked != 1 {
			return zero, errNoLockRow
		}

		return fn(ctx)
	})
}

// write runs fn like writeValue.
func write(ctx context.Context, fn func(ctx context.Context) error) error {
	_, err := writeValue(ctx, func(ctx context.Context) (struct{}, error) { return struct{}{}, fn(ctx) })

	return err
}

// migrations returns the migrations that create the notification tables. Their names match the
// Laravel Rust crate's, since both create the same tables. With a connection, each migration
// creates its tables in a transaction of its own on that connection, as Laravel PHP's migrator runs
// a migration on the connection it names, and the migrator records it on its own connection. The
// migrator holds no transaction meanwhile, so a connection to the migrator's own database, which
// is a pool of its own, doesn't wait for the write lock that the migrator's transaction holds on
// SQLite. laraveltest.RefreshDatabase migrates without the application, so it creates the tables
// on the database it migrates.
func migrations(connection string) []db.Migration {
	list := []db.Migration{{
		Name: "2026_12_04_000000_create_inertia_notifications_tables",
		Run:  createTables,
	}, {
		Name: "2026_12_08_000000_create_inertia_notifications_digest_and_push_tables",
		Run:  createDigestAndPushTables,
	}}
	if connection != "" {
		for i, migration := range list {
			list[i].NoTransaction = true
			list[i].Run = func(ctx context.Context) error { return db.Transaction(tables(ctx), migration.Run) }
		}
	}

	return list
}

// createDigestAndPushTables creates the tables of digests and Web Push, the same as the Laravel
// Rust crate's.
func createDigestAndPushTables(ctx context.Context) error {
	err := schema.Create(ctx, "inertia_notification_digests", func(table *schema.Blueprint) {
		table.ID()
		table.String("owner")
		table.String("notification_id")
		table.String("kind")
		table.String("category")
		table.String("channel")
		table.JSON("data")
		table.Boolean("unless_read")
		table.Boolean("in_inbox")
		table.BigInteger("digest_at")
		table.BigInteger("send_at")
		table.BigInteger("created_at")
		table.String("lease").Nullable()
		table.BigInteger("lease_until").Nullable()
		// The default name is longer than the 64 characters MySQL allows.
		table.Unique("owner", "notification_id", "channel").Name("inertia_notification_digests_delivery_unique")
		table.Index("send_at", "owner", "channel")
	})
	if err != nil {
		return err
	}

	err = schema.Create(ctx, "inertiaui_push_devices", func(table *schema.Blueprint) {
		table.ID()
		table.String("owner")
		table.String("endpoint_hash").Unique()
		table.Text("endpoint")
		table.Binary("p256dh")
		table.Binary("auth")
		table.BigInteger("expires_at").Nullable()
		table.Text("user_agent").Nullable()
		table.String("vapid_key")
		table.BigInteger("updated_at")
		table.BigInteger("revision").Default(0)
		table.Index("owner", "updated_at", "id")
	})
	if err != nil {
		return err
	}

	return schema.Create(ctx, "inertiaui_push_jobs", func(table *schema.Blueprint) {
		table.ID()
		table.String("owner")
		table.String("delivery_id")
		table.Text("payload").Nullable()
		table.BigInteger("due_at")
		table.BigInteger("lease_until").Default(0)
		table.BigInteger("attempts").Default(0)
		table.Unique("owner", "delivery_id")
		table.Index("due_at", "lease_until")
		table.Foreign("owner", "delivery_id").References("iun_delivery_ids", "owner", "delivery").CascadeOnDelete()
	})
}

func createTables(ctx context.Context) error {
	err := schema.Create(ctx, "iun_items", func(table *schema.Blueprint) {
		table.BigIncrements("pk")
		table.String("id")
		// Announcements have no owner, since every recipient of their audience reads them.
		table.String("owner").Nullable()
		table.String("kind")
		table.String("category").Nullable()
		table.String("group_key").Nullable()
		table.String("context").Nullable()
		table.String("unique_key").Nullable()
		table.JSON("message")
		table.JSON("history")
		table.Boolean("keyed").Default(false)
		table.BigInteger("collapses_until").Nullable()
		table.Boolean("quiet").Default(false)
		table.Boolean("throttled").Default(false)
		table.BigInteger("created")
		table.String("audience").Nullable()
		table.BigInteger("expires").Nullable()
		table.Unique("owner", "id")
		table.Unique("owner", "unique_key")
		table.Index("owner", "created", "id")
		table.Index("owner", "group_key", "context", "collapses_until")
	})
	if err != nil {
		return err
	}

	// MySQL and MariaDB have no partial indexes. Announcement IDs are UUIDs the package makes.
	if dialect := db.From(ctx).Dialect(); dialect == db.Postgres || dialect == db.SQLite {
		if _, err := db.Exec(ctx, "create unique index iun_public_id on iun_items (id) where owner is null"); err != nil {
			return err
		}
	}

	err = schema.Create(ctx, "iun_state", func(table *schema.Blueprint) {
		table.ForeignID("item").References("iun_items", "pk").CascadeOnDelete()
		table.String("owner")
		table.BigInteger("read_at").Nullable()
		table.BigInteger("seen_at").Nullable()
		table.BigInteger("archived_at").Nullable()
		table.BigInteger("snoozed_until").Nullable()
		table.JSON("result").Nullable()
		table.BigInteger("dismissed_at").Nullable()
		table.Primary("item", "owner")
	})
	if err != nil {
		return err
	}

	err = schema.Create(ctx, "iun_delivery_ids", func(table *schema.Blueprint) {
		table.String("owner")
		table.String("delivery")
		table.ForeignID("item").References("iun_items", "pk").CascadeOnDelete()
		table.Primary("owner", "delivery")
		table.Index("item")
	})
	if err != nil {
		return err
	}

	err = schema.Create(ctx, "iun_mutes", func(table *schema.Blueprint) {
		table.String("owner")
		table.String("group_key")
		table.Primary("owner", "group_key")
	})
	if err != nil {
		return err
	}

	err = schema.Create(ctx, "iun_throttles", func(table *schema.Blueprint) {
		table.String("owner")
		table.String("category")
		table.BigInteger("hits")
		table.BigInteger("expires")
		table.Primary("owner", "category")
	})
	if err != nil {
		return err
	}

	err = schema.Create(ctx, "inertia_notification_preferences", func(table *schema.Blueprint) {
		table.String("owner")
		table.JSON("settings")
		table.Primary("owner")
	})
	if err != nil {
		return err
	}

	// Each write transaction updates this row first, so writers take turns on every database.
	err = schema.Create(ctx, "iun_locks", func(table *schema.Blueprint) {
		table.String("name")
		table.BigInteger("version")
		table.Primary("name")
	})
	if err != nil {
		return err
	}

	return db.Table("iun_locks").Insert(ctx, db.Values{"name": "writes", "version": 0})
}
