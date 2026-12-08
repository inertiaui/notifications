// Package notificationstest records the toasts of Laravel Go tests, and asserts on the
// notifications in a user's notification center and on those held for their digests:
//
//	func TestSendingAnInvoice(t *testing.T) {
//		client := tests.New(t)
//		toasts := notificationstest.FakeToasts(t, client)
//
//		client.Post("/invoices", url.Values{"amount": {"1500"}}).AssertRedirect("/invoices")
//
//		toasts.AssertFlashed("Invoice sent")
//		notificationstest.AssertInboxMessage(t, client.Context(), &customer, "Invoice INV-7 sent")
//	}
package notificationstest

import (
	"context"
	"encoding/json/v2"
	"fmt"
	"slices"
	"testing"

	laravel "go.laravel.com"
	"go.laravel.com/notificationtest"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/internal/recording"
)

// Toasts holds the toasts that an application delivered since [FakeToasts] started recording,
// as the frontend receives them. Its assertions report to the test passed to FakeToasts.
type Toasts struct {
	t        testing.TB
	recorded *recording.Toasts
}

// FakeToasts starts recording the toasts that the application of client delivers: the toasts it
// flashes for the next page, and those it sends in the X-InertiaUI-Toasts header. The toasts still
// reach the response, so the test may assert on the page as well. FakeToasts fails the test when
// the application already records its toasts.
func FakeToasts(t testing.TB, client interface{ Context() context.Context }) *Toasts {
	t.Helper()

	recorded := laravel.ServicesOf[*recording.Toasts](client.Context())
	if !recorded.Start() {
		t.Fatal("notificationstest: FakeToasts was already called for this client: keep the Toasts that call returned")
	}

	return &Toasts{t: t, recorded: recorded}
}

// Flashed returns the recorded toasts in delivery order, with their fields as the frontend
// receives them, such as "type", "title" and "description". Values are as encoding/json decodes
// them, so numbers are float64.
func (f *Toasts) Flashed() []map[string]any {
	f.t.Helper()

	encoded, err := json.Marshal(f.recorded.List())
	if err != nil {
		f.t.Fatalf("notificationstest: encoding the toasts: %v", err)
	}
	var flashed []map[string]any
	if err := json.Unmarshal(encoded, &flashed); err != nil {
		f.t.Fatalf("notificationstest: decoding the toasts: %v", err)
	}

	return flashed
}

// AssertFlashed fails the test unless a recorded toast has this title, as the user reads it.
func (f *Toasts) AssertFlashed(title string) {
	f.t.Helper()

	if len(matching(f.Flashed(), title)) == 0 {
		f.t.Errorf("notificationstest: no toast titled %q was flashed. Flashed: %s", title, titles(f.Flashed()))
	}
}

// AssertNotFlashed fails the test when a recorded toast has this title.
func (f *Toasts) AssertNotFlashed(title string) {
	f.t.Helper()

	if len(matching(f.Flashed(), title)) > 0 {
		f.t.Errorf("notificationstest: a toast titled %q was flashed", title)
	}
}

// AssertNothingFlashed fails the test when any toast was recorded.
func (f *Toasts) AssertNothingFlashed() {
	f.t.Helper()

	if flashed := f.Flashed(); len(flashed) > 0 {
		f.t.Errorf("notificationstest: expected no toasts. Flashed: %s", titles(flashed))
	}
}

// Messages returns every notification in the user's notification center, newest first, in
// every context, including archived and snoozed ones. Each has the fields the frontend receives,
// such as "title", "category" and "readAt". The user is a value or a pointer of the package's
// user type.
func Messages(t testing.TB, ctx context.Context, user any) []map[string]any {
	t.Helper()

	items, err := laravel.ServicesOf[*recording.Inbox](ctx).Items(ctx, user)
	if err != nil {
		t.Fatalf("notificationstest: reading the notification center: %v", err)
	}

	return items
}

// AssertInboxMessage fails the test unless the user has a notification with this title, as the
// user reads it.
func AssertInboxMessage(t testing.TB, ctx context.Context, user any, title string) {
	t.Helper()

	if len(matching(Messages(t, ctx, user), title)) == 0 {
		t.Errorf("notificationstest: the user has no notification titled %q. Notifications: %s", title, titles(Messages(t, ctx, user)))
	}
}

// AssertInboxMessageMissing fails the test when the user has a notification with this title.
func AssertInboxMessageMissing(t testing.TB, ctx context.Context, user any, title string) {
	t.Helper()

	if len(matching(Messages(t, ctx, user), title)) > 0 {
		t.Errorf("notificationstest: the user has a notification titled %q", title)
	}
}

// AssertNoInboxMessages fails the test when the user has any notification.
func AssertNoInboxMessages(t testing.TB, ctx context.Context, user any) {
	t.Helper()

	if items := Messages(t, ctx, user); len(items) > 0 {
		t.Errorf("notificationstest: expected no notifications. Notifications: %s", titles(items))
	}
}

// AssertMarkedRead fails the test unless the user has a notification with this title and each
// one is read. Without a title, every notification of the user must be read, and there must be
// one.
func AssertMarkedRead(t testing.TB, ctx context.Context, user any, title ...string) {
	t.Helper()

	assertEach(t, ctx, user, title, "read", func(item map[string]any) bool { return item["readAt"] != nil })
}

// AssertMarkedUnread fails the test unless the user has a notification with this title and each
// one is unread. Without a title, every notification of the user must be unread, and there must
// be one.
func AssertMarkedUnread(t testing.TB, ctx context.Context, user any, title ...string) {
	t.Helper()

	assertEach(t, ctx, user, title, "unread", func(item map[string]any) bool { return item["readAt"] == nil })
}

// AssertArchived fails the test unless the user has a notification with this title and each one
// is archived. Without a title, every notification of the user must be archived, and there must
// be one.
func AssertArchived(t testing.TB, ctx context.Context, user any, title ...string) {
	t.Helper()

	assertEach(t, ctx, user, title, "archived", func(item map[string]any) bool { return item["archivedAt"] != nil })
}

// Held returns the notifications held for the user's digests, oldest first. Each has the fields
// the frontend receives, such as "title" and "category", with the time its digest goes out in
// "sendAt", such as "2026-11-17T13:00:00+00:00", and the channels that hold it in "channels".
func Held(t testing.TB, ctx context.Context, user any) []map[string]any {
	t.Helper()

	held, err := laravel.ServicesOf[*recording.Digests](ctx).Held(ctx, user)
	if err != nil {
		t.Fatalf("notificationstest: reading the held notifications: %v", err)
	}

	return held
}

// AssertHeldForDigest fails the test unless a notification with this title, as the user reads it,
// is held for the user's digest.
func AssertHeldForDigest(t testing.TB, ctx context.Context, user any, title string) {
	t.Helper()

	if held := Held(t, ctx, user); len(matching(held, title)) == 0 {
		t.Errorf("notificationstest: no notification titled %q is held for a digest. Held: %s", title, titles(held))
	}
}

// AssertNotHeldForDigest fails the test when a notification with this title is held for the
// user's digest.
func AssertNotHeldForDigest(t testing.TB, ctx context.Context, user any, title string) {
	t.Helper()

	if len(matching(Held(t, ctx, user), title)) > 0 {
		t.Errorf("notificationstest: a notification titled %q is held for a digest", title)
	}
}

// AssertNothingHeldForDigest fails the test when any notification is held for the user's
// digest.
func AssertNothingHeldForDigest(t testing.TB, ctx context.Context, user any) {
	t.Helper()

	if held := Held(t, ctx, user); len(held) > 0 {
		t.Errorf("notificationstest: expected nothing to be held for a digest. Held: %s", titles(held))
	}
}

// DigestWith matches a digest that holds a notification with this title, as the user reads it,
// for the assertions of a notificationtest.Fake:
//
//	sent.AssertSentTo(&user, notificationstest.DigestWith[models.User]("Sophie commented on your post"))
func DigestWith[U any](title string) func(sent notificationtest.Sent[notifications.Digest[U]]) bool {
	return func(sent notificationtest.Sent[notifications.Digest[U]]) bool {
		return slices.ContainsFunc(sent.Notification.Items, func(item notifications.DigestItem) bool {
			return item.Title == title
		})
	}
}

func assertEach(t testing.TB, ctx context.Context, user any, title []string, state string, holds func(map[string]any) bool) {
	t.Helper()

	items := Messages(t, ctx, user)
	what := "notifications"
	if len(title) > 0 {
		items = matching(items, title[0])
		what = fmt.Sprintf("notifications titled %q", title[0])
	}
	if len(items) == 0 {
		t.Errorf("notificationstest: the user has no %s", what)

		return
	}
	for _, item := range items {
		if !holds(item) {
			t.Errorf("notificationstest: the user's %s aren't all %s", what, state)

			return
		}
	}
}

func matching(list []map[string]any, title string) []map[string]any {
	var found []map[string]any
	for _, entry := range list {
		if entry["title"] == title {
			found = append(found, entry)
		}
	}

	return found
}

func titles(list []map[string]any) string {
	names := make([]string, 0, len(list))
	for _, entry := range list {
		names = append(names, fmt.Sprintf("%q", entry["title"]))
	}

	return fmt.Sprint(names)
}
