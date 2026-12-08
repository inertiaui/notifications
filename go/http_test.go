package notifications_test

import (
	"net/http"
	"net/url"
	"reflect"
	"strconv"
	"testing"
	"time"

	"go.laravel.com/broadcast"
	"go.laravel.com/broadcasttest"
	"go.laravel.com/db"
	"go.laravel.com/inertia"
	"go.laravel.com/laraveltest"
	"go.laravel.com/routing"
	"go.laravel.com/str"
	"go.laravel.com/web"
	"go.laravel.com/webtest"

	notifications "github.com/inertiaui/notifications/go"
)

// The scenarios of rust/tests/http.rs, and the inbox fixture that tests/InboxTest.php records for
// Laravel PHP, Laravel Rust and the frontend.

const prefix = notifications.DefaultPrefix

var fifteenth = time.Date(2026, 11, 15, 10, 0, 0, 0, time.UTC)

func pageRoutes(route *routing.Router) {
	route.Get("/dashboard", func(r *web.Request) *web.Response {
		return inertia.Render("Dashboard")
	})
}

// body decodes a response of the notification center, and checks that no cache keeps it.
func body(t *testing.T, res *webtest.Response, status int) map[string]any {
	t.Helper()

	if res.Status != status {
		t.Fatalf("status %d, want %d: %s", res.Status, status, res.Body)
	}
	if cache := res.Header.Get("Cache-Control"); cache != "private, no-store" {
		t.Errorf("Cache-Control is %q, want private, no-store", cache)
	}

	return decode(t, []byte(res.Body))
}

func TestTheInboxFixtureRoundTripsThroughTheEndpoints(t *testing.T) {
	client := newClient(t, pageRoutes, func(cfg *notifications.Config) { cfg.BroadcastChanges = true })
	broadcasts := broadcasttest.New(client)
	client.TravelTo(fifteenth)
	user, other := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	want := fixture(t, "inbox.json")
	id := "9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47"

	send(t, client.Context(), &user, notifications.Message{
		ID:       id,
		Type:     `App\Notifications\InvoicePaid`,
		Title:    "Invoice INV-7 paid",
		Body:     "Sophie paid $120.00.",
		URL:      "/invoices/7",
		Actions:  []*notifications.Action{notifications.NewAction("Download receipt").URL("/invoices/7/receipt")},
		Category: "billing",
		Group:    "invoice:7",
		Toast:    notifications.ToastInfo,
		Data:     map[string]any{"invoice": 7},
	})

	for _, path := range []string{"", "/", "?cursor=malformed"} {
		index := body(t, client.ActingAs(&user).GetJSON(prefix+path), http.StatusOK)
		if !reflect.DeepEqual(index, want["index"]) {
			t.Errorf("GET %q answers\n%v\nwant\n%v", path, index, want["index"])
		}
	}

	client.TravelTo(fifteenth.Add(time.Minute))
	body(t, client.ActingAs(&other).PostJSON(prefix+"/"+id+"/read", nil), http.StatusNotFound)
	read := body(t, client.ActingAs(&user).WithHeader("X-Socket-ID", "10.55").PostJSON(prefix+"/"+id+"/read", nil), http.StatusOK)
	if !reflect.DeepEqual(read, want["read"]) {
		t.Errorf("reading answers\n%v\nwant\n%v", read, want["read"])
	}

	changed := broadcasts.Named("inertiaui.inbox.changed")
	if len(changed) != 1 {
		t.Fatalf("broadcast %d changes, want 1", len(changed))
	}
	if changed[0].Channels[0] != broadcast.Private(userChannel(user)) || changed[0].Socket != "10.55" {
		t.Errorf("the change went to %v, except %q", changed[0].Channels, changed[0].Socket)
	}
	if !reflect.DeepEqual(changed[0].Payload(), read) {
		t.Errorf("the broadcast holds %v, want the response %v", changed[0].Payload(), read)
	}
}

func TestEveryKindOfChangeBroadcastsInTheFixturesShape(t *testing.T) {
	client := newClient(t, pageRoutes, func(cfg *notifications.Config) {
		cfg.BroadcastChanges = true
		cfg.Actions = []string{"snooze", "archive", "mute", "delete"}
		cfg.Preferences.Pause.Enabled = true
	})
	broadcasts := broadcasttest.New(client)
	client.TravelTo(fifteenth)
	user := newUser(t, client, "taylor")
	invoice, comment, renew := "9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47", "3f6a2c1d-8e4b-4d7a-b2c9-0e5f1a7d6b38", "7b2e9f4a-1c6d-4e8b-a3f5-2d9c0b6e8a14"

	send(t, client.Context(), &user, notifications.Message{
		ID: invoice, Type: `App\Notifications\InvoicePaid`, Title: "Invoice INV-7 paid",
		Category: "billing", Group: "invoice:7", Key: "invoice-7",
	})
	send(t, client.Context(), &user, notifications.Message{ID: comment, Type: `App\Notifications\CommentPosted`, Title: "Sophie commented"})
	send(t, client.Context(), &user, notifications.Message{ID: renew, Type: `App\Notifications\RenewDomain`, Title: "Renew the domain"})
	snooze(t, client, renew, fifteenth.Add(5*time.Minute))

	steps := []struct {
		minute int
		path   string
		body   any
	}{
		{1, "/seen", map[string]any{"before": "2026-11-15T10:00:00+00:00", "ids": []string{invoice}}},
		{2, "/read", map[string]any{"category": "billing"}},
		{3, "/archive", map[string]any{"read": true}},
		{4, "/batch", map[string]any{"action": "read", "ids": []string{comment}}},
		{4, "/" + comment + "/delete", nil},
		{4, "/" + invoice + "/mute", nil},
		{4, "/pause", map[string]any{"until": "2026-11-15T12:00:00+00:00"}},
	}
	for _, step := range steps {
		client.TravelTo(fifteenth.Add(time.Duration(step.minute) * time.Minute))
		body(t, client.ActingAs(&user).PostJSON(prefix+step.path, step.body), http.StatusOK)
	}
	client.TravelTo(fifteenth.Add(5 * time.Minute))
	client.Command("inertia-notifications:unsnooze").AssertSuccessful()
	updated, err := notifications.UpdateFor(client.Context(), &user, "invoice-7", notifications.Message{
		Title: "Invoice INV-7 refunded", Body: "Sophie got $120.00 back.",
	})
	if err != nil || updated != 1 {
		t.Fatalf("UpdateFor updated %d: %v", updated, err)
	}

	changed := broadcasts.Named("inertiaui.inbox.changed")
	if len(changed) != 9 {
		t.Fatalf("broadcast %d changes, want 9", len(changed))
	}
	byKind := map[string]any{}
	for _, b := range changed {
		change := b.Payload()["change"].(map[string]any)
		byKind[change["kind"].(string)] = change
	}
	want := fixture(t, "inbox.json")["changes"].(map[string]any)
	for kind, change := range want {
		if !reflect.DeepEqual(byKind[kind], change) {
			t.Errorf("the %s change is\n%v\nwant\n%v", kind, byKind[kind], change)
		}
	}
}

func TestTheSharedPropMatchesTheFixture(t *testing.T) {
	client := newClient(t, pageRoutes, func(cfg *notifications.Config) {
		cfg.BroadcastAnnouncements = true
		cfg.Actions = []string{"snooze", "archive", "mute", "delete"}
		cfg.Tabs = []notifications.Tab{{Key: "releases", Label: "Releases", Category: "product", Data: map[string]any{"major": true}}}
		cfg.Selectable = false
		cfg.CategoryFilter = []notifications.FilterCategory{{Key: "billing"}}
		cfg.Preferences.Categories = []notifications.Category{{Key: "billing", Label: "Billing"}, {Key: "product", Label: "Product updates"}}
		cfg.Preferences.Pause = notifications.PauseMenu{Enabled: true, Presets: []any{15, "tomorrow"}}
	})
	client.TravelTo(fifteenth)
	user := newUser(t, client, "taylor")
	team := int64(1)
	user.TeamID = &team
	if _, err := db.Table("users").WhereEq("id", user.ID).Update(client.Context(), db.Values{"team_id": team}); err != nil {
		t.Fatal(err)
	}
	send(t, client.Context(), &user, notifications.Message{
		ID: "9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47", Type: `App\Notifications\InvoicePaid`,
		Title: "Invoice INV-7 paid", Category: "billing",
	})
	body(t, client.ActingAs(&user).PostJSON(prefix+"/pause", map[string]any{"until": "2026-11-15T12:00:00+00:00"}), http.StatusOK)

	page := decode(t, []byte(inertiaClient(client.ActingAs(&user)).Get("/dashboard").AssertOK().Body))
	shared := page["props"].(map[string]any)[notifications.Prop].(map[string]any)
	want := fixture(t, "inbox.json")["shared"].(map[string]any)

	// On Laravel Go, the channel is the user model's morph name and ID, and the context is the one
	// that InboxRoute returns. The user identity is a hash, and push_test.go compares the push field,
	// which needs Web Push enabled.
	if shared["channel"] != userChannel(user) || shared["context"] != "team-1" {
		t.Errorf("channel %v and context %v", shared["channel"], shared["context"])
	}
	if identity, _ := shared["user"].(string); len(identity) != 43 {
		t.Errorf("user identity %v, want a base64url SHA-256 hash", shared["user"])
	}
	for _, key := range []string{"channel", "context", "user", "push"} {
		delete(shared, key)
		delete(want, key)
	}
	if !reflect.DeepEqual(shared, want) {
		t.Errorf("the shared prop is\n%v\nwant\n%v", shared, want)
	}

	guest := decode(t, []byte(inertiaClient(client.NewBrowser()).Get("/dashboard").AssertOK().Body))
	if props := guest["props"].(map[string]any); props[notifications.Prop] != nil {
		t.Errorf("a guest receives %v, want null", props[notifications.Prop])
	}
}

func TestEndpointsCheckTheUserTheActionsAndTheInput(t *testing.T) {
	client := newClient(t, pageRoutes)
	user := newUser(t, client, "taylor")
	id := "9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47"

	for _, path := range []string{"", "/counts", "/preferences"} {
		if res := client.GetJSON(prefix + path); res.Status != http.StatusUnauthorized {
			t.Errorf("a guest's GET %q gives %d, want 401", path, res.Status)
		}
	}
	as := client.ActingAs(&user)
	for path, input := range map[string]any{
		"/" + id + "/delete": nil,
		"/pause":             nil,
		"/" + id + "/wobble": nil,
		"/not-an-id/read":    nil,
		"/unknown":           nil,
	} {
		body(t, as.PostJSON(prefix+path, input), http.StatusNotFound)
	}
	body(t, as.GetJSON(prefix+"/not-an-id"), http.StatusNotFound)
	for _, path := range []string{"?per_page=101", "?per_page=0", "?filter=unsupported"} {
		body(t, as.GetJSON(prefix+path), http.StatusUnprocessableEntity)
	}
	for path, input := range map[string]any{
		"/preferences": map[string]any{"timezone": "UTC"},
		"/seen/items":  map[string]any{"ids": []string{"someone-else"}},
		"/batch":       map[string]any{"action": "snooze", "ids": []string{id}, "until": "1970-01-01T00:00:00Z"},
		"/read":        map[string]any{"ids": "not a list"},
	} {
		invalid := body(t, as.PostJSON(prefix+path, input), http.StatusUnprocessableEntity)
		if _, ok := invalid["errors"].(map[string]any); !ok || invalid["message"] == "" {
			t.Errorf("POST %s answers %v, want a message and errors", path, invalid)
		}
	}
	if batch := body(t, as.PostJSON(prefix+"/batch", map[string]any{"action": "delete", "ids": []string{id}}), http.StatusNotFound); batch["message"] == nil {
		t.Errorf("a disabled batch action answers %v", batch)
	}
	body(t, as.PostBody(prefix+"/read", "text/plain", []byte("{}")), http.StatusUnsupportedMediaType)
}

func TestOpeningANotificationReadsItAndVisitsItsURL(t *testing.T) {
	client := newClient(t, pageRoutes)
	sender := newUser(t, client, "taylor")
	other := newUser(t, client, "abigail")

	for _, target := range []struct {
		url, header, location string
		status                int
	}{
		// Inertia visits a redirect with a fragment itself, so it keeps the fragment.
		{"/billing?tab=open#due", "X-Inertia-Redirect", "/billing?tab=open#due", http.StatusConflict},
		{"billing", "Location", "/billing", http.StatusFound},
		{"http://example.com/billing", "Location", "/billing", http.StatusFound},
		{"https://example.test/a", "X-Inertia-Location", "https://example.test/a", http.StatusConflict},
		{"javascript:alert(1)", "Location", "/", http.StatusFound},
		{"", "Location", "/", http.StatusFound},
	} {
		id := str.UUID()
		send(t, client.Context(), &sender, notifications.Message{ID: id, Title: "Invoice", URL: target.url})
		if res := client.ActingAs(&other).WithoutRedirects().Get(prefix + "/" + id + "/open"); res.Status != http.StatusNotFound {
			t.Errorf("another user opening %q gets %d, want 404", target.url, res.Status)
		}
		res := inertiaClient(client.ActingAs(&sender).WithoutRedirects()).Get(prefix + "/" + id + "/open")
		if res.Status != target.status || res.Header.Get(target.header) != target.location {
			t.Errorf("opening %q gives %d with %s %q, want %d with %q", target.url, res.Status, target.header, res.Header.Get(target.header), target.status, target.location)
		}
		read := body(t, client.ActingAs(&sender).GetJSON(prefix+"/"+id), http.StatusOK)["item"].(map[string]any)
		if read["readAt"] == nil {
			t.Errorf("opening %q didn't read the notification", target.url)
		}
	}
}

// snooze snoozes a notification until a time, as the panel does.
func snooze(t *testing.T, client *laraveltest.Client, id string, until time.Time) {
	t.Helper()

	pk, err := db.Table("iun_items").WhereEq("id", id).Value[int64](client.Context(), "pk")
	if err != nil {
		t.Fatal(err)
	}
	owner, err := db.Table("iun_items").WhereEq("id", id).Value[string](client.Context(), "owner")
	if err != nil {
		t.Fatal(err)
	}
	_, err = db.Table("iun_state").Upsert(client.Context(), []db.Values{{
		"item": pk, "owner": owner, "snoozed_until": until.Unix(),
	}}, []string{"item", "owner"}, []string{"snoozed_until"})
	if err != nil {
		t.Fatal(err)
	}
}

// userChannel returns the private channel of a user's notification center.
func userChannel(user User) string {
	return "user." + strconv.FormatInt(user.ID, 10)
}

func TestTheNotificationsPageScrollsThroughEveryNotification(t *testing.T) {
	client := newClient(t, func(route *routing.Router) {
		route.Get("/notifications", func(r *web.Request) *web.Response {
			return inertia.Render("Notifications", notifications.Page(r, notifications.PerPage(2)), inertia.Props{"team": "Acme"})
		})
	})
	user := newUser(t, client, "taylor")
	start := client.Now().Truncate(time.Second)
	for i, title := range []string{"First", "Second", "Third"} {
		client.TravelTo(start.Add(time.Duration(i) * time.Minute))
		send(t, client.Context(), &user, notifications.Message{Title: title, Category: "billing"})
	}

	page := inertiaClient(client.ActingAs(&user)).Get("/notifications?filter=wobble&category=billing").AssertOK()
	props := decode(t, []byte(page.Body))["props"].(map[string]any)
	list := props["notifications"].(map[string]any)
	if props["filter"] != "all" || props["category"] != "billing" || props["team"] != "Acme" {
		t.Errorf("the page's props are %v", props)
	}
	if got := toastTitles(list["data"].([]any)); got != "Third,Second" || list["prev_cursor"] != nil || list["next_cursor"] == nil {
		t.Errorf("the first page is %v", list)
	}
	scroll := decode(t, []byte(page.Body))["scrollProps"].(map[string]any)["notifications"].(map[string]any)
	if scroll["pageName"] != "cursor" || scroll["nextPage"] != list["next_cursor"] || scroll["currentPage"] != float64(1) {
		t.Errorf("the scroll metadata is %v", scroll)
	}

	next := inertiaClient(client.ActingAs(&user)).
		WithHeader("X-Inertia-Partial-Component", "Notifications").
		WithHeader("X-Inertia-Partial-Data", "notifications").
		Get("/notifications?cursor=" + url.QueryEscape(list["next_cursor"].(string))).AssertOK()
	more := decode(t, []byte(next.Body))["props"].(map[string]any)["notifications"].(map[string]any)
	if got := toastTitles(more["data"].([]any)); got != "First" || more["prev_cursor"] == nil || more["next_cursor"] != nil {
		t.Errorf("the next page is %v", more)
	}

	counts, err := notifications.CountsOf(client.Context(), &user)
	if err != nil || counts.Unread != 3 || counts.Unseen != 3 || counts.Categories["billing"] != 3 {
		t.Errorf("CountsOf gives %+v, %v", counts, err)
	}
	id := more["data"].([]any)[0].(map[string]any)["id"].(string)
	for _, want := range []bool{true, false} {
		if read, err := notifications.MarkAsRead(client.Context(), &user, id); err != nil || read != want {
			t.Errorf("MarkAsRead gives %v, %v, want %v", read, err, want)
		}
	}
	other := newUser(t, client, "abigail")
	if read, err := notifications.MarkAsRead(client.Context(), &other, id); err != nil || read {
		t.Errorf("another user's MarkAsRead gives %v, %v", read, err)
	}
	if counts, _ := notifications.CountsOf(client.Context(), &user); counts.Unread != 2 {
		t.Errorf("after MarkAsRead, %d are unread", counts.Unread)
	}
}
