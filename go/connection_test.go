package notifications_test

import (
	"context"
	"errors"
	"net/http"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/broadcasttest"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/mail"
	"go.laravel.com/mailtest"
	"go.laravel.com/routing"
	"go.laravel.com/schema"
	"go.laravel.com/str"
	"go.laravel.com/web"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
)

// The scenarios of tests/DatabaseConnectionTest.php: a multi-tenant application keeps the
// notification tables on its central database, while its requests run on a tenant's database.

// tenancy binds each request to the tenant connection, as the middleware of a multi-tenant
// application switches a request to the database of its tenant.
type tenancy struct{}

func (tenancy) Handle(r *web.Request, next web.Next) *web.Response {
	return next(r.WithContext(db.Connection(r, "tenant")))
}

// tenantClient returns a test client of an application whose central connection holds the
// notification tables, as INERTIA_NOTIFICATIONS_DB_CONNECTION names it. The default database
// holds the users and the migrations table, and the requests run on the tenant connection, an
// empty database. A query of the package on another connection than the central one fails, since
// only the central one has the tables.
func tenantClient(t *testing.T, routes func(route *routing.Router), configure ...func(cfg *notifications.Config)) *laraveltest.Client {
	t.Helper()

	return centralClient(t, "central.sqlite", routes, configure...)
}

// centralClient returns a client as tenantClient does, whose central connection opens the SQLite
// database in the file central, which may be the default database's file, app.sqlite.
func centralClient(t *testing.T, central string, routes func(route *routing.Router), configure ...func(cfg *notifications.Config)) *laraveltest.Client {
	t.Helper()

	dir := t.TempDir()
	app := options(routes, configure...)
	app.Configure = func(cfg *config.Config, _ *config.Env) {
		cfg.Database.Connections = map[string]config.Connection{
			"central": {URL: "sqlite://" + filepath.Join(dir, central)},
			"tenant":  {URL: "sqlite::memory:"},
		}
	}
	middleware := app.Middleware
	app.Middleware = func(m *laravel.Middleware, cfg *config.Config) {
		middleware(m, cfg)
		m.Web.Prepend(tenancy{})
	}
	client := laraveltest.New(t, app, laraveltest.Env(map[string]string{
		"DATABASE_URL":                        "sqlite://" + filepath.Join(dir, "app.sqlite"),
		"INERTIA_NOTIFICATIONS_DB_CONNECTION": "central",
	}))
	client.Command("migrate").AssertSuccessful()

	return client
}

// tenantOf returns the context of client on the tenant connection.
func tenantOf(client *laraveltest.Client) context.Context {
	return db.Connection(client.Context(), "tenant")
}

// tablesOn returns the names of the tables of the database that ctx's queries run on.
func tablesOn(t *testing.T, ctx context.Context) []string {
	t.Helper()

	tables, err := schema.Tables(ctx)
	if err != nil {
		t.Fatal(err)
	}
	names := []string{}
	for _, table := range tables {
		names = append(names, table.Name)
	}
	slices.Sort(names)

	return names
}

func TestTheMigrationsCreateTheTablesOnTheConfiguredConnection(t *testing.T) {
	client := tenantClient(t, nil)
	ctx := client.Context()

	if got, want := tablesOn(t, db.Connection(ctx, "central")), []string{
		"inertia_notification_digests", "inertia_notification_preferences", "inertiaui_push_devices", "inertiaui_push_jobs",
		"iun_delivery_ids", "iun_items", "iun_locks", "iun_mutes", "iun_state", "iun_throttles",
	}; !slices.Equal(got, want) {
		t.Errorf("the central connection has the tables %v, want %v", got, want)
	}
	// The migrator keeps the migrations table on its own connection, as on Laravel PHP.
	if got := tablesOn(t, ctx); !slices.Equal(got, []string{"migrations", "users"}) {
		t.Errorf("the default connection has the tables %v, want the migrations and the users", got)
	}
	if got := tablesOn(t, tenantOf(client)); len(got) != 0 {
		t.Errorf("the tenant connection has the tables %v, want none", got)
	}
	ran, err := db.Table("migrations").OrderBy("id").Pluck[string](ctx, "migration")
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Contains(ran, "2026_12_04_000000_create_inertia_notifications_tables") ||
		!slices.Contains(ran, "2026_12_08_000000_create_inertia_notifications_digest_and_push_tables") {
		t.Errorf("the migrator recorded %v, want the package's migrations", ran)
	}
	client.Command("migrate").AssertSuccessful().AssertErrorOutputContains("No pending migrations found.")
}

func TestTheMigrationsRunOnAConnectionToTheDefaultDatabase(t *testing.T) {
	// An application whose central database is its default one names it as a connection too,
	// which opens a pool of its own. The migration creates the tables there while the migrator
	// holds no transaction on the default pool, which would hold SQLite's write lock.
	client := centralClient(t, "app.sqlite", nil)
	user := newUser(t, client, "taylor")

	if got := tablesOn(t, client.Context()); !slices.Contains(got, "iun_items") || !slices.Contains(got, "users") {
		t.Errorf("the default database has the tables %v, want the package's and the users", got)
	}
	send(t, tenantOf(client), &user, notifications.Message{Title: "Welcome"})
	notificationstest.AssertInboxMessage(t, client.Context(), &user, "Welcome")
}

func TestTheConnectionDefaultsToItsEnvironmentVariableAndMustBeConfigured(t *testing.T) {
	// tenantClient names the central connection in the environment only, which the other tests
	// of this file read and write.
	named := func(configure ...func(cfg *notifications.Config)) laravel.Options {
		app := options(nil, configure...)
		app.Config = laraveltest.Config()
		app.Env = config.NewEnv(map[string]string{"INERTIA_NOTIFICATIONS_DB_CONNECTION": "central"})

		return app
	}
	if _, err := laravel.New(named()); err == nil || !strings.Contains(err.Error(),
		`notifications: the Connection "central", which INERTIA_NOTIFICATIONS_DB_CONNECTION sets by default, isn't a connection in config.Database.Connections`) {
		t.Errorf("a Connection that isn't configured gives %v", err)
	}

	// The package's configure functions run after it reads the environment.
	app, err := laravel.New(named(func(cfg *notifications.Config) { cfg.Connection = "" }))
	if err != nil {
		t.Fatal(err)
	}
	if err := app.Close(); err != nil {
		t.Fatal(err)
	}
}

func TestATenantsNotificationsFollowThePreferencesAndMutesSavedThere(t *testing.T) {
	client := tenantClient(t, nil, func(cfg *notifications.Config) {
		cfg.Preferences.Categories = []notifications.Category{{Key: "comments", Label: "Comments"}, {Key: "billing", Label: "Billing"}}
	})
	user := newUser(t, client, "taylor")
	tenant := tenantOf(client)

	update(t, tenant, &user, notifications.PreferenceChange{Categories: map[string]map[string]bool{"comments": {"mail": false}}})
	if err := notifications.Mute(tenant, &user, "thread:8"); err != nil {
		t.Fatal(err)
	}
	for _, thread := range []string{"thread:7", "thread:8"} {
		message := notifications.Message{ID: str.UUID(), Title: "Reply in " + thread, Category: "comments", Group: thread}
		if got := notify(t, tenant, &user, message, "mail"); got != notifications.DecisionDisabled {
			t.Errorf("Decide gives %q for the mail of %s, want disabled", got, thread)
		}
	}

	// While the user has the notification center off for a category, the mail claims a once key
	// by itself.
	update(t, tenant, &user, notifications.PreferenceChange{Categories: map[string]map[string]bool{"billing": {"inbox": false}}})
	invoice := notifications.Message{ID: str.UUID(), Title: "Invoice paid", Category: "billing", Once: "invoice-7"}
	if got := decide(t, tenant, &user, invoice, "mail"); got != notifications.DecisionSend {
		t.Errorf("Decide gives %q for the mail of a once key, want send", got)
	}

	if got := titles(notificationstest.Messages(t, tenant, &user)); got != "Reply in thread:7" {
		t.Errorf("the user has the notifications %q, want only the one of the thread they didn't mute", got)
	}
	if muted, err := notifications.Muted(tenant, &user, "thread:8"); err != nil || !muted {
		t.Errorf("Muted gives %v, %v, want the thread muted", muted, err)
	}
	if stored, err := db.Table("iun_items").Count(db.Connection(client.Context(), "central")); err != nil || stored != 1 {
		t.Errorf("the central connection holds %d notifications, %v, want 1", stored, err)
	}
}

func TestATenantsRequestsListAndChangeTheNotificationsOfTheUser(t *testing.T) {
	client := tenantClient(t, pageRoutes, func(cfg *notifications.Config) {
		cfg.Preferences.Categories = []notifications.Category{{Key: "billing", Label: "Billing"}}
	})
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	thread := notifications.Message{ID: str.UUID(), Title: "Thread started", Group: "thread:1"}
	send(t, ctx, &user, thread)
	announcement, err := notifications.Announcement{Message: notifications.Message{Title: "Scheduled maintenance"}}.Publish(ctx)
	if err != nil {
		t.Fatal(err)
	}
	as := client.ActingAs(&user)

	list := body(t, as.GetJSON(prefix), http.StatusOK)
	if items, _ := list["items"].([]any); len(items) != 2 || list["counts"].(map[string]any)["unread"] != float64(2) {
		t.Errorf("the list is %v, want the notification and the announcement, unread", list)
	}
	read := body(t, as.PostJSON(prefix+"/"+announcement+"/read", nil), http.StatusOK)
	if unread := read["counts"].(map[string]any)["unread"]; unread != float64(1) {
		t.Errorf("after reading the announcement, %v are unread, want 1", unread)
	}
	body(t, as.PostJSON(prefix+"/"+thread.ID+"/mute", nil), http.StatusOK)
	body(t, as.PostJSON(prefix+"/preferences", map[string]any{
		"preferences": map[string]any{"billing": map[string]bool{"inbox": false}},
	}), http.StatusOK)
	page := decode(t, []byte(inertiaClient(as).Get("/dashboard").AssertOK().Body))
	if shared := page["props"].(map[string]any)[notifications.Prop].(map[string]any); shared["unread"] != float64(1) {
		t.Errorf("the shared prop is %v, want 1 unread", shared)
	}

	if muted, err := notifications.Muted(ctx, &user, "thread:1"); err != nil || !muted {
		t.Errorf("Muted gives %v, %v, want the thread the request muted", muted, err)
	}
	if prefs, err := notifications.PreferencesOf(ctx, &user); err != nil || prefs.Allows("billing", "inbox") {
		t.Errorf("PreferencesOf gives %v, want billing off in the notification center", err)
	}
}

func TestTheDigestCommandSendsTheMailThatATenantHeld(t *testing.T) {
	// The first digest fails, so its run releases the batch. The next one outlasts its lease,
	// which its run renews while the mail waits.
	const lease = 60 * time.Millisecond
	attempts := 0
	client := tenantClient(t, nil, digestPreferences, func(cfg *notifications.Config) {
		cfg.DigestMail = func(ctx context.Context, _ any, _ *notifications.DigestMail) error {
			if attempts++; attempts == 1 {
				return errors.New("the mail server is down")
			}
			select {
			case <-ctx.Done():
				return context.Cause(ctx)
			case <-time.After(4 * lease):
				return nil
			}
		}
	})
	client.TravelTo(monday)
	user := newUser(t, client, "taylor")
	tenant := tenantOf(client)
	update(t, tenant, &user, notifications.PreferenceChange{Timezone: "America/New_York"})
	update(t, tenant, &user, daily)

	if got := notify(t, tenant, &user, comment("Sophie commented on issue #42"), "mail"); got != notifications.DecisionHeld {
		t.Fatalf("Decide gives %q, want held", got)
	}
	notificationstest.AssertHeldForDigest(t, tenant, &user, "Sophie commented on issue #42")

	mails := mailtest.New(client)
	due := time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC)
	sendDigests(t, client, due).AssertErrorOutputContains("Sent 0 digests.").
		AssertErrorOutputContains("1 digests failed and wait for the next run.")
	notifications.SetDigestLease(client.Context(), lease)
	sendDigests(t, client, due).AssertErrorOutputContains("Sent 1 digests.").AssertErrorOutputMissing("failed")
	if sent := mails.Sent[notifications.DigestMail](); len(sent) != 1 || sent[0].Mailable.Sections[0].Items[0].Title != "Sophie commented on issue #42" {
		t.Errorf("the digests are %v", mails.Emails())
	}
	notificationstest.AssertNothingHeldForDigest(t, client.Context(), &user)
}

func TestThePackageLoadsUsersOnTheConnectionOfItsCaller(t *testing.T) {
	// The users live on the default connection only, so the commands and changes that load a user
	// find them there while they read the notification tables on the central connection. The
	// code that the package calls back into runs on the caller's connection too.
	client := tenantClient(t, nil, digestPreferences, func(cfg *notifications.Config) {
		cfg.BroadcastChanges = true
		cfg.DigestMail = func(ctx context.Context, user any, _ *notifications.DigestMail) error {
			_, err := db.Table("users").WhereEq("email", user.(*User).Email).Exists(ctx)

			return err
		}
	})
	client.TravelTo(monday)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Sophie commented on issue #42"), "mail")
	if held, err := db.Table("inertia_notification_digests").Count(db.Connection(ctx, "central")); err != nil || held != 1 {
		t.Fatalf("the central connection holds %d notifications for the digest, %v, want 1", held, err)
	}

	mails := mailtest.New(client)
	sendDigests(t, client, time.Date(2026, 11, 17, 8, 0, 0, 0, time.UTC)).
		AssertErrorOutputContains("Sent 1 digests.").AssertErrorOutputMissing("failed")
	mails.AssertSent(func(_ notifications.DigestMail, sent *mail.Email) bool {
		return slices.ContainsFunc(sent.To, func(to mail.Address) bool { return to.Email == user.Email })
	})

	// A change by key loads the user of each notification to broadcast it.
	broadcasts := broadcasttest.New(client)
	send(t, ctx, &user, notifications.Message{ID: str.UUID(), Title: "Expense submitted", Key: "expense-7"})
	if changed, err := notifications.Complete(ctx, "expense-7", "Approved"); err != nil || changed != 1 {
		t.Fatalf("Complete changed %d notifications, %v, want 1", changed, err)
	}
	if got := broadcasts.Named("inertiaui.inbox.changed"); len(got) != 1 {
		t.Errorf("broadcast %d changes, want 1", len(got))
	}
}

func TestATenantsDevicesReceiveThePushesThatTheCommandSends(t *testing.T) {
	service := &pushService{statuses: map[string]int{}}
	client := tenantClient(t, pageRoutes, func(cfg *notifications.Config) {
		cfg.Push.Enabled = true
		cfg.Push.Transport = service
	})
	user := newUser(t, client, "taylor")
	tenant := tenantOf(client)
	as := client.ActingAs(&user)
	subscribe(t, as, "laptop")
	if push := sharedPush(t, as).(map[string]any); push["subscribed"] != true {
		t.Errorf("the shared prop's push field is %v, want the browser's device subscribed", push)
	}
	notificationstest.CreatePushDevice(t, tenant, &user)
	if devices := devicesOf(t, tenant, &user); len(devices) != 2 {
		t.Fatalf("the user has %d devices, want 2", len(devices))
	}

	send(t, tenant, &user, notifications.Message{Title: "Invoice INV-7 paid", Push: true})
	client.Command("inertia-notifications:check-push").AssertSuccessful().
		AssertOutputContains("Devices 2 (0 on an older key, 0 expired)").AssertOutputContains("Queued pushes 1")
	client.Command("inertia-notifications:send-pushes").AssertSuccessful().AssertOutputContains("2/2 devices accepted a push.")
	if pushes := service.sent(); len(pushes) != 2 || pushedPayload(t, pushes[0])["title"] != "Invoice INV-7 paid" {
		t.Errorf("the push service received %d pushes, want the notification's on both devices", len(pushes))
	}

	body(t, as.PostJSON(prefix+"/push/unsubscribe", map[string]any{"endpoint": subscription("laptop")["endpoint"]}), http.StatusOK)
	if devices := devicesOf(t, tenant, &user); len(devices) != 1 {
		t.Errorf("after unsubscribing, the user has %d devices, want 1", len(devices))
	}
}

func TestThePruneAndUnsnoozeCommandsChangeTheTablesOfTheConnection(t *testing.T) {
	client := tenantClient(t, nil)
	client.TravelTo(fifteenth)
	user := newUser(t, client, "taylor")
	tenant := tenantOf(client)
	send(t, tenant, &user, notifications.Message{Title: "Old"})

	client.TravelTo(fifteenth.Add(100 * 24 * time.Hour))
	send(t, tenant, &user, notifications.Message{Title: "Snoozed", Key: "export-7"})
	n, err := notifications.FindByKey(tenant, &user, "export-7")
	if err != nil {
		t.Fatal(err)
	}
	if err := n.Snooze(tenant, fifteenth.Add(100*24*time.Hour+time.Hour)); err != nil {
		t.Fatal(err)
	}

	client.Travel(2 * time.Hour)
	client.Command("inertia-notifications:unsnooze").AssertSuccessful().AssertErrorOutputContains("Brought back 1 snoozed notifications.")
	client.Command("inertia-notifications:prune").AssertSuccessful().AssertErrorOutputContains("Deleted 1 notifications.")
	items := notificationstest.Messages(t, tenant, &user)
	if titles(items) != "Snoozed" || items[0]["snoozedUntil"] != nil {
		t.Errorf("the user has %v, want the snoozed notification back and the old one pruned", items)
	}
}

func TestBroadcastsWaitForTheTransactionOfTheCaller(t *testing.T) {
	client := tenantClient(t, nil, func(cfg *notifications.Config) { cfg.BroadcastNotifications = true })
	broadcasts := broadcasttest.New(client)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	rollBack := errors.New("roll back")
	arrived := func() int { return len(broadcasts.Named("inertiaui.inbox.arrived")) }

	// A notification commits on the central connection right away, and its arrival waits for the
	// caller's transaction on the tenant connection, which discards it when it rolls back.
	err := db.Transaction(tenantOf(client), func(ctx context.Context) error {
		send(t, ctx, &user, notifications.Message{Title: "Sent in a tenant"})
		notificationstest.AssertInboxMessage(t, client.Context(), &user, "Sent in a tenant")
		if arrived() != 0 {
			t.Error("the arrival was broadcast before the tenant's transaction ended")
		}

		return rollBack
	})
	if !errors.Is(err, rollBack) || arrived() != 0 {
		t.Errorf("the rolled back transaction gives %v and broadcasts %d arrivals, want none", err, arrived())
	}
	if err := db.Transaction(tenantOf(client), func(ctx context.Context) error {
		send(t, ctx, &user, notifications.Message{Title: "Committed in a tenant"})

		return nil
	}); err != nil || arrived() != 1 {
		t.Errorf("the committed transaction gives %v and broadcasts %d arrivals, want 1", err, arrived())
	}

	// A transaction of the caller on the central connection holds the notification too.
	err = db.Transaction(db.Connection(ctx, "central"), func(ctx context.Context) error {
		send(t, ctx, &user, notifications.Message{Title: "Sent in the central database"})

		return rollBack
	})
	if !errors.Is(err, rollBack) || arrived() != 1 {
		t.Errorf("the rolled back transaction gives %v and broadcasts %d arrivals, want only the earlier one", err, arrived())
	}
	notificationstest.AssertInboxMessageMissing(t, ctx, &user, "Sent in the central database")
}
