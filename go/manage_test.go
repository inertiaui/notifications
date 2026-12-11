package notifications_test

import (
	"net/http"
	"reflect"
	"testing"
	"time"

	"go.laravel.com/broadcast"
	"go.laravel.com/broadcasttest"
	"go.laravel.com/db"
	"go.laravel.com/eventtest"
	"go.laravel.com/str"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
)

// The functions that change a user's notifications, threads and preferences from the
// application's own code, which the PHP facade and the Rust center offer too.

func TestFindChangesOneNotificationOfItsUser(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) { cfg.BroadcastChanges = true })
	ctx := client.Context()
	user, other := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	approval := notifications.Message{ID: str.UUID(), Title: "Expense 7 needs approval", Type: "expense-submitted"}
	send(t, ctx, &user, approval)
	send(t, ctx, &user, notifications.Message{Title: "Welcome"})
	broadcasts := broadcasttest.New(client)

	if _, err := notifications.Find(ctx, &other, approval.ID); !db.IsNotFound(err) {
		t.Fatalf("another user finds the notification: %v", err)
	}
	found, err := notifications.Find(ctx, &user, approval.ID)
	if err != nil {
		t.Fatal(err)
	}
	if found.Type != "expense-submitted" || found.Message.Title != "Expense 7 needs approval" || found.ReadAt != nil {
		t.Errorf("found %+v", found)
	}

	if err := found.Complete(ctx, "Approved by :name", map[string]any{"name": "Taylor"}); err != nil {
		t.Fatal(err)
	}
	if found.Result != "Approved by :name" {
		t.Errorf("the result reads %q after Complete", found.Result)
	}
	if item := byTitle(t, notificationstest.Messages(t, ctx, &user), "Expense 7 needs approval"); item["result"] != "Approved by Taylor" {
		t.Errorf("the user reads the result %v", item["result"])
	}

	tomorrow := time.Now().Add(24 * time.Hour).Truncate(time.Second)
	if err := found.Snooze(ctx, tomorrow); err != nil {
		t.Fatal(err)
	}
	if found.SnoozedUntil == nil || !found.SnoozedUntil.Equal(tomorrow) {
		t.Errorf("snoozed until %v, want %v", found.SnoozedUntil, tomorrow)
	}
	if counts, err := notifications.CountsOf(ctx, &user); err != nil || counts.Unread != 1 {
		t.Errorf("a snoozed notification counts: %+v, %v", counts, err)
	}
	if err := found.Unsnooze(ctx); err != nil {
		t.Fatal(err)
	}
	if err := found.Archive(ctx); err != nil {
		t.Fatal(err)
	}
	if found.ArchivedAt == nil || found.SnoozedUntil != nil {
		t.Errorf("after Unsnooze and Archive: archived %v, snoozed %v", found.ArchivedAt, found.SnoozedUntil)
	}
	if err := found.MarkAsRead(ctx); err != nil {
		t.Fatal(err)
	}
	if found.ReadAt == nil || found.SeenAt == nil {
		t.Errorf("MarkAsRead left read %v, seen %v", found.ReadAt, found.SeenAt)
	}
	if err := found.RevertResult(ctx); err != nil {
		t.Fatal(err)
	}
	if found.Result != "" {
		t.Errorf("RevertResult left %q", found.Result)
	}

	// Each change reached the user's panels, and none reached the other user's.
	changes := broadcasts.Named("inertiaui.inbox.changed")
	if len(changes) != 6 {
		t.Errorf("broadcast %d changes, want 6", len(changes))
	}
	for _, change := range changes {
		if !reflect.DeepEqual(change.Channels, []broadcast.Channel{broadcast.Private(userChannel(user))}) {
			t.Errorf("a change went to %v", change.Channels)
		}
	}

	if err := found.Delete(ctx); err != nil {
		t.Fatal(err)
	}
	if _, err := notifications.Find(ctx, &user, approval.ID); !db.IsNotFound(err) {
		t.Errorf("a deleted notification is found: %v", err)
	}
	notificationstest.AssertInboxMessage(t, ctx, &user, "Welcome")
}

func TestFindByKeyFindsTheNotificationOfItsUser(t *testing.T) {
	client := newClient(t, nil)
	ctx := client.Context()
	user, other := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	// The other user holds the same key, and got it first.
	send(t, ctx, &other, notifications.Message{ID: str.UUID(), Title: "Exporting the payroll…", Key: "export-7"})
	export := notifications.Message{ID: str.UUID(), Title: "Exporting the invoices…", Key: "export-7"}
	send(t, ctx, &user, export)
	send(t, ctx, &user, notifications.Message{ID: str.UUID(), Title: "Exporting the invoices again…", Key: "export-7"})
	send(t, ctx, &user, notifications.Message{ID: str.UUID(), Title: "Welcome", Once: "welcome"})

	// The notification that replaced the first export by its key keeps the first export's ID.
	found, err := notifications.FindByKey(ctx, &user, "export-7")
	if err != nil {
		t.Fatal(err)
	}
	if found.ID != export.ID || found.Message.Title != "Exporting the invoices again…" {
		t.Errorf("found %s %q, want %s %q", found.ID, found.Message.Title, export.ID, "Exporting the invoices again…")
	}

	if _, err := notifications.UpdateFor(ctx, &user, "export-7", notifications.Message{Title: "The invoices are ready"}); err != nil {
		t.Fatal(err)
	}
	if found, err = notifications.FindByKey(ctx, &user, "export-7"); err != nil || found.ID != export.ID || found.Message.Title != "The invoices are ready" {
		t.Errorf("after the update, found %+v, %v", found, err)
	}

	if found, err = notifications.FindByKey(ctx, &user, "welcome"); err != nil || found.Message.Title != "Welcome" {
		t.Errorf("by its once key, found %+v, %v", found, err)
	}
	if _, err := notifications.FindByKey(ctx, &other, "welcome"); !db.IsNotFound(err) {
		t.Errorf("another user finds the notification: %v", err)
	}
	if _, err := notifications.FindByKey(ctx, &user, "export-8"); !db.IsNotFound(err) {
		t.Errorf("a key without a notification gives %v", err)
	}
}

func TestCompleteMuteAndCountsInWorkWithoutANotificationID(t *testing.T) {
	client := newClient(t, nil)
	ctx := client.Context()
	user, other := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	for _, to := range []*User{&user, &other} {
		send(t, ctx, to, notifications.Message{Title: "Expense 7 needs approval", Key: "expense-7"})
	}
	results := func() []any {
		return []any{
			byTitle(t, notificationstest.Messages(t, ctx, &user), "Expense 7 needs approval")["result"],
			byTitle(t, notificationstest.Messages(t, ctx, &other), "Expense 7 needs approval")["result"],
		}
	}

	if changed, err := notifications.Complete(ctx, "expense-7", "Approved by :name", map[string]any{"name": "Nuno"}); err != nil || changed != 2 {
		t.Fatalf("Complete changed %d, %v", changed, err)
	}
	if changed, err := notifications.CompleteFor(ctx, &other, "expense-7", "Approved"); err != nil || changed != 1 {
		t.Fatalf("CompleteFor changed %d, %v", changed, err)
	}
	if got := results(); !reflect.DeepEqual(got, []any{"Approved by Nuno", "Approved"}) {
		t.Errorf("the results are %v", got)
	}
	if _, err := notifications.RevertResultFor(ctx, &user, "expense-7"); err != nil {
		t.Fatal(err)
	}
	if got := results(); !reflect.DeepEqual(got, []any{nil, "Approved"}) {
		t.Errorf("after RevertResultFor, the results are %v", got)
	}
	if changed, err := notifications.RevertResult(ctx, "expense-7"); err != nil || changed != 2 {
		t.Errorf("RevertResult changed %d, %v", changed, err)
	}

	if err := notifications.Mute(ctx, &user, "discussion:3"); err != nil {
		t.Fatal(err)
	}
	send(t, ctx, &user, notifications.Message{Title: "Muted reply", Group: "discussion:3"})
	send(t, ctx, &other, notifications.Message{Title: "Reply", Group: "discussion:3"})
	notificationstest.AssertInboxMessageMissing(t, ctx, &user, "Muted reply")
	notificationstest.AssertInboxMessage(t, ctx, &other, "Reply")
	if muted, err := notifications.Muted(ctx, &other, "discussion:3"); err != nil || muted {
		t.Errorf("another user's thread is muted: %v, %v", muted, err)
	}
	if err := notifications.Unmute(ctx, &user, "discussion:3"); err != nil {
		t.Fatal(err)
	}
	if muted, err := notifications.Muted(ctx, &user, "discussion:3"); err != nil || muted {
		t.Errorf("an unmuted thread is muted: %v, %v", muted, err)
	}

	team := int64(1)
	member := newUser(t, client, "nuno")
	member.TeamID = &team
	send(t, ctx, &member, notifications.Message{Title: "Team 1 invoice", Context: "team-1"})
	send(t, ctx, &member, notifications.Message{Title: "Team 2 invoice", Context: "team-2"})
	send(t, ctx, &member, notifications.Message{Title: "Team 2 deploy", Context: "team-2"})
	for context, want := range map[string]int{"team-1": 1, "team-2": 2, "": 3} {
		if counts, err := notifications.CountsIn(ctx, &member, context); err != nil || counts.Unread != want {
			t.Errorf("CountsIn %q: %+v, %v, want %d unread", context, counts, err, want)
		}
	}
}

func TestImportKeepsTheOriginalTimesOnce(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) { cfg.BroadcastNotifications = true })
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	broadcasts := broadcasttest.New(client)
	sent := time.Date(2025, 3, 4, 10, 0, 0, 0, time.UTC)
	read := sent.Add(time.Hour)
	old := notifications.Message{ID: str.UUID(), Type: "invoice-paid", Title: "Invoice 1 paid"}

	for range 2 {
		if err := notifications.Import(ctx, &user, old, sent, &read); err != nil {
			t.Fatal(err)
		}
	}
	if err := notifications.Import(ctx, &user, notifications.Message{ID: str.UUID(), Title: "Invoice 2 paid"}, sent.Add(time.Minute), nil); err != nil {
		t.Fatal(err)
	}
	if err := notifications.Import(ctx, &user, notifications.Message{Title: "No ID"}, sent, nil); err == nil {
		t.Error("Import accepted a message without an ID")
	}

	items := notificationstest.Messages(t, ctx, &user)
	if titles(items) != "Invoice 2 paid,Invoice 1 paid" {
		t.Fatalf("imported %s", titles(items))
	}
	if items[1]["type"] != "invoice-paid" || items[1]["createdAt"] != "2025-03-04T10:00:00+00:00" || items[1]["readAt"] != "2025-03-04T11:00:00+00:00" {
		t.Errorf("the first import is %v", items[1])
	}
	if items[0]["readAt"] != nil {
		t.Errorf("an unread import reads %v", items[0]["readAt"])
	}
	// Every import counts as seen when it was sent, so none adds to the bell.
	for _, item := range items {
		if item["seenAt"] != item["createdAt"] {
			t.Errorf("%s was seen at %v, want when it was sent", item["title"], item["seenAt"])
		}
	}
	if counts, err := notifications.CountsOf(ctx, &user); err != nil || counts.Unread != 1 || counts.Unseen != 0 {
		t.Errorf("the imports count %+v, want 1 unread and none unseen: %v", counts, err)
	}
	if arrived := broadcasts.Named("inertiaui.inbox.arrived"); len(arrived) != 0 {
		t.Errorf("an import broadcast %d arrivals", len(arrived))
	}

	// An import leaves the notification that holds its key alone.
	current := notifications.Message{ID: str.UUID(), Title: "Export ready", Key: "export"}
	send(t, ctx, &user, current)
	if err := notifications.Import(ctx, &user, notifications.Message{ID: str.UUID(), Title: "Export started", Key: "export"}, sent, nil); err != nil {
		t.Fatal(err)
	}
	if found, err := notifications.FindByKey(ctx, &user, "export"); err != nil || found == nil || found.ID != current.ID || found.Message.Title != "Export ready" {
		t.Errorf("after the import, the key holds %+v: %v", found, err)
	}
}

func TestPreferencesChangeFromCodeAndDispatchWhatChanged(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) {
		fixturePreferences(cfg)
		cfg.Preferences.Categories = append(cfg.Preferences.Categories, notifications.Category{Key: "product", OptIn: true})
		cfg.Preferences.Pause.Enabled = true
	})
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	dispatched := eventtest.New(client)

	prefs, err := notifications.PreferencesOf(ctx, &user)
	if err != nil {
		t.Fatal(err)
	}
	if !prefs.Allows("billing", "mail") || prefs.Allows("product", "mail") || !prefs.Allows("security", "mail") || !prefs.Allows("unlisted", "mail") {
		t.Errorf("the defaults allow billing %v, opt-in product %v, locked security %v, unlisted %v",
			prefs.Allows("billing", "mail"), prefs.Allows("product", "mail"), prefs.Allows("security", "mail"), prefs.Allows("unlisted", "mail"))
	}

	// Comments already send to the inbox, so only billing and product changed.
	prefs, err = notifications.UpdatePreferences(ctx, &user, notifications.PreferenceChange{
		Categories:  map[string]map[string]bool{"billing": {"mail": false}, "comments": {"inbox": true}, "product": {"mail": true}},
		Frequencies: map[string]notifications.Frequency{"billing": notifications.Daily},
		Timezone:    "Europe/Amsterdam",
	})
	if err != nil {
		t.Fatal(err)
	}
	if prefs.Allows("billing", "mail") || !prefs.Allows("product", "mail") || prefs.Frequency("billing") != notifications.Daily || prefs.Timezone().String() != "Europe/Amsterdam" {
		t.Errorf("after the update: billing %v, product %v, frequency %q, timezone %v",
			prefs.Allows("billing", "mail"), prefs.Allows("product", "mail"), prefs.Frequency("billing"), prefs.Timezone())
	}
	dispatched.AssertDispatched(func(e notifications.PreferencesChanged[User]) bool {
		return e.User.ID == user.ID &&
			reflect.DeepEqual(e.Categories, map[string]map[string]bool{"billing": {"mail": false}, "product": {"mail": true}}) &&
			reflect.DeepEqual(e.Frequencies, map[string]notifications.Frequency{"billing": notifications.Daily}) &&
			e.Channels == nil && e.NotificationHours == nil
	})

	if _, err := notifications.UpdatePreferences(ctx, &user, notifications.PreferenceChange{Channels: map[string]bool{"mail": false}}); err != nil {
		t.Fatal(err)
	}
	if prefs, _ = notifications.PreferencesOf(ctx, &user); prefs.ChannelEnabled("mail") || prefs.Allows("product", "mail") || !prefs.Allows("security", "mail") {
		t.Errorf("with mail off: channel %v, product %v, locked security %v", prefs.ChannelEnabled("mail"), prefs.Allows("product", "mail"), prefs.Allows("security", "mail"))
	}
	if _, err := notifications.UpdatePreferences(ctx, &user, notifications.PreferenceChange{Timezone: "Mars/Olympus"}); err == nil {
		t.Error("UpdatePreferences accepted an unknown timezone")
	}
	dispatched.AssertDispatchedTimes[notifications.PreferencesChanged[User]](2)

	until := time.Now().Add(2 * time.Hour).Truncate(time.Second)
	if err := notifications.Pause(ctx, &user, until); err != nil {
		t.Fatal(err)
	}
	if prefs, _ = notifications.PreferencesOf(ctx, &user); prefs.PausedUntil() == nil || !prefs.PausedUntil().Equal(until) {
		t.Errorf("paused until %v, want %v", prefs.PausedUntil(), until)
	}
	dispatched.AssertDispatched(func(e notifications.Paused[User]) bool { return e.User.ID == user.ID && e.Until.Equal(until) })
	if err := notifications.Resume(ctx, &user); err != nil {
		t.Fatal(err)
	}
	if err := notifications.Resume(ctx, &user); err != nil {
		t.Fatal(err)
	}
	dispatched.AssertDispatchedTimes[notifications.Resumed[User]](1)
	if err := notifications.Pause(ctx, &user, time.Now().Add(-time.Minute)); err == nil {
		t.Error("Pause accepted a time in the past")
	}

	// The settings page and the pause menu dispatch the same events for the signed-in user.
	as := client.ActingAs(&user)
	body(t, as.PostJSON(prefix+"/preferences", map[string]any{"channels": map[string]bool{"mail": true}}), http.StatusOK)
	body(t, as.PostJSON(prefix+"/pause", map[string]any{"until": until.Format(time.RFC3339)}), http.StatusOK)
	dispatched.AssertDispatched(func(e notifications.PreferencesChanged[User]) bool {
		return e.User != nil && e.User.ID == user.ID && reflect.DeepEqual(e.Channels, map[string]bool{"mail": true})
	})
	dispatched.AssertDispatchedTimes[notifications.Paused[User]](2)
}

func TestPausingNeedsThePauseMenu(t *testing.T) {
	client := newClient(t, nil)
	user := newUser(t, client, "taylor")

	if err := notifications.Pause(client.Context(), &user, time.Now().Add(time.Hour)); err == nil {
		t.Error("Pause works without Preferences.Pause.Enabled")
	}
}

// byTitle returns the notification with this title.
func byTitle(t *testing.T, items []map[string]any, title string) map[string]any {
	t.Helper()

	for _, item := range items {
		if item["title"] == title {
			return item
		}
	}
	t.Fatalf("no notification titled %q in %s", title, titles(items))

	return nil
}
