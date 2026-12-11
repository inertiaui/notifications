package notifications_test

import (
	"cmp"
	"context"
	"fmt"
	"net/http"
	"net/url"
	"os"
	"reflect"
	"strconv"
	"strings"
	"testing"
	"time"

	"go.laravel.com/auth"
	"go.laravel.com/broadcasttest"
	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/model"
	"go.laravel.com/notification"
	"go.laravel.com/routing"
	"go.laravel.com/str"
	"go.laravel.com/web"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
)

// The scenarios of rust/tests/inbox.rs, through the inbox channel and the endpoints.

func titles(items []map[string]any) string {
	list := make([]string, 0, len(items))
	for _, item := range items {
		list = append(list, item["title"].(string))
	}

	return strings.Join(list, ",")
}

func only(t *testing.T, client *laraveltest.Client, user *User) map[string]any {
	t.Helper()

	items := notificationstest.Messages(t, client.Context(), user)
	if len(items) != 1 {
		t.Fatalf("the user has %d notifications (%s), want 1", len(items), titles(items))
	}

	return items[0]
}

func TestRetriesCollapsesAndKeysKeepOneNotification(t *testing.T) {
	client := newClient(t, nil)
	user, other := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	ctx := client.Context()
	as := client.ActingAs(&user)
	grouped := notifications.Message{Title: ":actors commented", Group: "pr", Collapse: time.Hour}
	anne, bob := grouped, grouped
	anne.Actor, bob.Actor = &notifications.Actor{Name: "Anne"}, &notifications.Actor{Name: "Bob"}
	first, second := str.UUID(), str.UUID()

	anne.ID = first
	send(t, ctx, &user, anne)
	body(t, as.PostJSON(prefix+"/"+first+"/read", nil), http.StatusOK)
	bob.ID = second
	send(t, ctx, &user, bob)
	send(t, ctx, &user, bob)

	collapsed := only(t, client, &user)
	if collapsed["id"] != first || collapsed["title"] != "Bob and Anne commented" || collapsed["total"] != float64(2) || collapsed["readAt"] != nil {
		t.Errorf("the collapsed notification is %v, want the first, unread, with both actors", collapsed)
	}

	// An archived notification doesn't collapse the next one.
	body(t, as.PostJSON(prefix+"/"+first+"/archive", nil), http.StatusOK)
	anne.ID = str.UUID()
	client.Travel(time.Second)
	send(t, ctx, &user, anne)
	if items := notificationstest.Messages(t, ctx, &user); len(items) != 2 || items[0]["id"] != anne.ID {
		t.Errorf("after archiving, the next notification is %v, want a new one", items)
	}
	deleteNotifications(t, ctx)

	// A key replaces its notification, and a once key stores a notification only once.
	paid := notifications.Message{ID: str.UUID(), Type: "invoice", Title: "Paid", Key: "invoice", Once: "paid-1"}
	send(t, ctx, &user, paid)
	body(t, as.PostJSON(prefix+"/"+paid.ID+"/archive", nil), http.StatusOK)
	send(t, ctx, &user, notifications.Message{ID: str.UUID(), Type: "refund", Title: "Refunded", Key: "invoice", Once: "refund-1"})
	replaced := only(t, client, &user)
	if replaced["id"] != paid.ID || replaced["type"] != "refund" || replaced["title"] != "Refunded" || replaced["archivedAt"] != nil || replaced["total"] != float64(1) {
		t.Errorf("the replaced notification is %v, want the refund, back in the list", replaced)
	}
	paid.ID = str.UUID()
	send(t, ctx, &user, paid)
	if replayed := only(t, client, &user); replayed["title"] != "Refunded" {
		t.Errorf("a once key that came again replaced the notification: %v", replayed)
	}

	// Updating and retracting by key reach every user's notification, or one user's.
	send(t, ctx, &other, notifications.Message{Title: "Paid", Key: "invoice"})
	updated, err := notifications.Update(ctx, "invoice", notifications.Message{Title: "New content", Group: "different"})
	if err != nil || updated != 2 {
		t.Fatalf("Update changed %d notifications: %v", updated, err)
	}
	if content := only(t, client, &user); content["title"] != "New content" || content["group"] != nil || content["type"] != "refund" {
		t.Errorf("the updated notification is %v, want the new title with its type and group", content)
	}
	retracted, err := notifications.RetractFor(ctx, &user, "invoice")
	if err != nil || retracted != 1 {
		t.Fatalf("RetractFor deleted %d notifications: %v", retracted, err)
	}
	notificationstest.AssertNoInboxMessages(t, ctx, &user)
	notificationstest.AssertInboxMessage(t, ctx, &other, "New content")
	if missing, err := notifications.Update(ctx, "unknown", notifications.Message{Title: "Nothing"}); err != nil || missing != 0 {
		t.Errorf("updating an unknown key changed %d: %v", missing, err)
	}
}

func TestTextsReplaceBooleansAndNilAsLaravelDoes(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) {
		cfg.Translate = func(_ context.Context, key string) string {
			return strings.ReplaceAll(key, "welcome", "Hi :name,")
		}
	})
	user := newUser(t, client, "taylor")

	send(t, client.Context(), &user, notifications.Message{
		Title:   ":Name [:on] [:off] [:none] [:names] #:id",
		Replace: map[string]any{"name": "anne", "names": "everyone", "on": true, "off": false, "none": nil, "id": int64(9007199254740993)},
		Body:    "welcome :NAME",
		BodyReplace: map[string]any{
			"name": "tina",
		},
	})

	// An integer keeps every digit, also above the precision of a float64.
	item := only(t, client, &user)
	if item["title"] != "Anne [1] [] [] [everyone] #9007199254740993" || item["body"] != "Hi tina, TINA" {
		t.Errorf("the texts read %q and %q", item["title"], item["body"])
	}
}

// sendTwice is a job that sends its user two notifications.
type sendTwice struct{ User User }

func (j sendTwice) Handle(ctx context.Context) error {
	for _, title := range []string{"Invoice paid", "Comment posted"} {
		if err := notification.Send(ctx, sent{notifications.Message{Title: title}}, &j.User); err != nil {
			return err
		}
	}

	return nil
}

func TestEachSendInAJobStoresItsOwnNotification(t *testing.T) {
	opts := options(nil)
	opts.Jobs = []any{sendTwice{}}
	client := laraveltest.New(t, opts,
		laraveltest.Env(map[string]string{"DATABASE_URL": cmp.Or(os.Getenv("TEST_DATABASE_URL"), "sqlite::memory:")}),
		laraveltest.RefreshDatabase,
	)
	user := newUser(t, client, "taylor")

	client.Attempt(sendTwice{user}).AssertSucceeded()

	// Both arrive in the same second, so their order isn't asserted.
	if items := notificationstest.Messages(t, client.Context(), &user); len(items) != 2 {
		t.Fatalf("the job stored %q, want both notifications", titles(items))
	}
	notificationstest.AssertInboxMessage(t, client.Context(), &user, "Invoice paid")
	notificationstest.AssertInboxMessage(t, client.Context(), &user, "Comment posted")
}

func TestAMessageNeedsAUUIDAndWholeSeconds(t *testing.T) {
	for name, message := range map[string]notifications.Message{
		"an ID that isn't a UUID":    {ID: "invoice-86", Title: "x"},
		"a collapse in milliseconds": {Title: "x", Group: "pr", Collapse: 1500 * time.Millisecond},
		"a wait in milliseconds":     {Title: "x", UnlessReadWithin: 500 * time.Millisecond, WaitingChannels: []string{"mail"}},
	} {
		if err := message.Validate(); err == nil {
			t.Errorf("a message with %s is valid", name)
		}
	}
}

func TestBroadcastCountsIncludeTheAnnouncementsOfTheUsersAudience(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) {
		cfg.BroadcastNotifications, cfg.BroadcastChanges = true, true
	})
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	broadcasts := broadcasttest.New(client)
	if _, err := (notifications.Announcement{Message: notifications.Message{Title: "For customers"}, Audience: "customers"}).Publish(ctx); err != nil {
		t.Fatal(err)
	}
	unread := func(event string) any {
		t.Helper()

		sent := broadcasts.Named(event)
		if len(sent) == 0 {
			t.Fatalf("nothing broadcast %s", event)
		}

		return sent[len(sent)-1].Payload()["counts"].(map[string]any)["unread"]
	}

	// A notification that replaces another one broadcasts the counts with its arrival.
	send(t, ctx, &user, notifications.Message{Title: "Export started", Key: "export"})
	send(t, ctx, &user, notifications.Message{Title: "Export finished", Key: "export"})
	if got := unread("inertiaui.inbox.arrived"); got != float64(2) {
		t.Errorf("the arrival counts %v unread, want the notification and the announcement", got)
	}
	if _, err := notifications.Update(ctx, "export", notifications.Message{Title: "Export ready"}); err != nil {
		t.Fatal(err)
	}
	if got := unread("inertiaui.inbox.changed"); got != float64(2) {
		t.Errorf("the update counts %v unread, want the notification and the announcement", got)
	}
}

func TestATabMatchesItsValueAndNotAnArrayThatHoldsIt(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) {
		cfg.Tabs = []notifications.Tab{{Key: "urgent", Data: map[string]any{"level": "high"}}}
	})
	user := newUser(t, client, "taylor")
	for _, level := range []any{"high", []string{"high"}, "low"} {
		send(t, client.Context(), &user, notifications.Message{Title: fmt.Sprint(level), Data: map[string]any{"level": level}})
	}

	items := body(t, client.ActingAs(&user).GetJSON(prefix+"?filter=urgent"), http.StatusOK)["items"].([]any)
	if len(items) != 1 || items[0].(map[string]any)["title"] != "high" {
		t.Errorf("the tab lists %v, want only the notification whose level is high", items)
	}
}

func TestAnnouncementsReachTheirAudienceUntilTheyExpire(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) { cfg.BroadcastAnnouncements = true })
	broadcasts := broadcasttest.New(client)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	message := notifications.Message{Title: "Maintenance tonight", Group: "ops"}

	for name, rejected := range map[string]notifications.Message{
		"a key":      {Title: "x", Key: "maintenance"},
		"a once key": {Title: "x", Once: "maintenance"},
		"a collapse": {Title: "x", Group: "ops", Collapse: time.Minute},
		"a mention":  {Title: "x", Mention: true},
		"a wait":     {Title: "x", UnlessReadWithin: time.Minute, WaitingChannels: []string{"mail"}},
		"a result":   {Title: "x", Actions: []*notifications.Action{notifications.NewAction("Approve").Post("/").Result("Approved")}},
	} {
		if _, err := (notifications.Announcement{Message: rejected}).Publish(ctx); err == nil {
			t.Errorf("an announcement with %s was published", name)
		}
	}

	published, err := notifications.Announcement{Message: message}.Publish(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, announcement := range []notifications.Announcement{
		{Message: notifications.Message{Title: "For owners"}, Audience: "owners"},
		{Message: notifications.Message{Title: "Expired"}, ExpiresAt: client.Now().Add(-time.Second)},
		{Message: notifications.Message{Title: "Another team", Context: "team-2"}},
		{Message: notifications.Message{Title: "For customers"}, Audience: "customers", ExpiresAt: client.Now().Add(time.Hour)},
	} {
		if _, err := announcement.Publish(ctx); err != nil {
			t.Fatal(err)
		}
	}

	index := body(t, client.ActingAs(&user).GetJSON(prefix), http.StatusOK)
	seen := map[string]map[string]any{}
	for _, item := range index["items"].([]any) {
		seen[item.(map[string]any)["title"].(string)] = item.(map[string]any)
	}
	everyone, customers := seen["Maintenance tonight"], seen["For customers"]
	if len(seen) != 2 || everyone == nil || customers == nil {
		t.Fatalf("the user sees %v, want the announcement for everyone and the one for customers", index["items"])
	}
	if everyone["id"] != published || everyone["announcement"] != true || customers["expiresAt"] == nil {
		t.Errorf("the announcements are %v and %v", everyone, customers)
	}
	if unread := index["counts"].(map[string]any)["unread"]; unread != float64(2) {
		t.Errorf("the user has %v unread, want 2", unread)
	}
	published2 := broadcasts.Named("inertiaui.announcement.published")
	if len(published2) != 5 || published2[0].Payload()["id"] != published {
		t.Errorf("broadcast %d announcements, want 5", len(published2))
	}

	// Reading an announcement is the user's own.
	body(t, client.ActingAs(&user).PostJSON(prefix+"/"+published+"/read", nil), http.StatusOK)
	other := newUser(t, client, "abigail")
	if unread := body(t, client.ActingAs(&other).GetJSON(prefix+"/counts"), http.StatusOK)["counts"].(map[string]any)["unread"]; unread != float64(2) {
		t.Errorf("another user has %v unread, want 2", unread)
	}

	client.Travel(2 * time.Hour)
	client.Command("inertia-notifications:prune").AssertSuccessful()
	count, err := db.Table("iun_items").Count(ctx)
	if err != nil || count != 3 {
		t.Errorf("pruning left %d notifications, want the 3 that don't expire: %v", count, err)
	}
}

func TestPagesFiltersAndCountsFollowTheUsersContext(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) {
		cfg.Tabs = []notifications.Tab{{Key: "majors", Category: "releases", Data: map[string]any{"major": true}}}
	})
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	team := int64(7)
	user.TeamID = &team
	if _, err := db.Table("users").WhereEq("id", user.ID).Update(ctx, db.Values{"team_id": team}); err != nil {
		t.Fatal(err)
	}

	start := client.Now().Truncate(time.Second)
	for i, message := range []notifications.Message{
		{Title: "Everywhere", Category: "social"},
		{Title: "In this team", Category: "social", Context: "team-7"},
		{Title: "In another team", Category: "social", Context: "team-8"},
		{Title: "Major release", Category: "releases", Data: map[string]any{"major": true}},
		{Title: "Minor release", Category: "releases", Data: map[string]any{"major": false}},
	} {
		client.TravelTo(start.Add(time.Duration(i) * time.Minute))
		send(t, ctx, &user, message)
	}

	as := client.ActingAs(&user)
	var listed []string
	cursor := ""
	for range 5 {
		page := body(t, as.GetJSON(prefix+"?per_page=2&cursor="+url.QueryEscape(cursor)), http.StatusOK)
		for _, item := range page["items"].([]any) {
			listed = append(listed, item.(map[string]any)["title"].(string))
		}
		next, _ := page["nextCursor"].(string)
		if cursor = next; cursor == "" {
			break
		}
	}
	if got := strings.Join(listed, ","); got != "Minor release,Major release,In this team,Everywhere" {
		t.Errorf("the pages list %q", got)
	}

	counts := body(t, as.GetJSON(prefix+"/counts"), http.StatusOK)["counts"].(map[string]any)
	want := map[string]any{"social": float64(2), "releases": float64(2)}
	if counts["unread"] != float64(4) || !reflect.DeepEqual(counts["categories"], want) || counts["context"] != "team-7" {
		t.Errorf("the counts are %v", counts)
	}

	list := func(query string) string {
		t.Helper()

		var titles []string
		for _, item := range body(t, as.GetJSON(prefix+"?"+query), http.StatusOK)["items"].([]any) {
			titles = append(titles, item.(map[string]any)["title"].(string))
		}

		return strings.Join(titles, ",")
	}
	if got := list("filter=majors"); got != "Major release" {
		t.Errorf("the custom tab lists %q", got)
	}
	if got := list("category=social"); got != "In this team,Everywhere" {
		t.Errorf("the category filter lists %q", got)
	}

	ids := map[string]string{}
	for _, item := range notificationstest.Messages(t, ctx, &user) {
		ids[item["title"].(string)] = item["id"].(string)
	}
	// Changes reach only the notifications of the user's context, so the other team's stays unread.
	body(t, as.PostJSON(prefix+"/batch", map[string]any{"action": "read", "ids": []string{ids["Minor release"], ids["In this team"], ids["In another team"]}}), http.StatusOK)
	body(t, as.PostJSON(prefix+"/batch", map[string]any{"action": "snooze", "ids": []string{ids["Major release"]}, "until": start.Add(time.Hour).Format(time.RFC3339)}), http.StatusOK)
	if got := list("filter=unread"); got != "Everywhere" {
		t.Errorf("the unread tab lists %q", got)
	}
	if got := list("filter=snoozed"); got != "Major release" {
		t.Errorf("the snoozed tab lists %q", got)
	}
	body(t, as.PostJSON(prefix+"/archive", map[string]any{"read": true}), http.StatusOK)
	if got := list("filter=archived"); got != "Minor release,In this team" {
		t.Errorf("the archived tab lists %q", got)
	}
	notificationstest.AssertArchived(t, ctx, &user, "Minor release")
	notificationstest.AssertMarkedRead(t, ctx, &user, "In this team")
	notificationstest.AssertMarkedUnread(t, ctx, &user, "In another team")

	// The snoozed notification comes back at the top once its time has come.
	client.TravelTo(start.Add(time.Hour))
	client.Command("inertia-notifications:unsnooze").AssertSuccessful()
	if got := list(""); got != "Major release,Everywhere" {
		t.Errorf("after the snooze, the list is %q", got)
	}
}

func TestThrottlesMutesAndPreferencesKeepNotificationsQuiet(t *testing.T) {
	client := newClient(t, func(route *routing.Router) {
		route.Post("/comment", func(r *web.Request) *web.Response {
			user := auth.User[User](r)
			if err := notification.Send(r, sent{notifications.Message{Title: "Comment", Category: "comments", Toast: notifications.ToastInfo}}, user); err != nil {
				return web.Fail(err)
			}

			return web.JSON(map[string]bool{"sent": true})
		})
	}, func(cfg *notifications.Config) {
		cfg.BroadcastNotifications = true
		cfg.Throttle = map[string]notifications.Throttle{"comments": {Limit: 1, Per: time.Minute}}
		cfg.Preferences.Categories = []notifications.Category{{Key: "comments"}, {Key: "billing"}, {Key: "security", Locked: true}}
	})
	broadcasts := broadcasttest.New(client)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	as := client.ActingAs(&user)

	res := as.WithHeader(notifications.HeaderToasts, "").PostJSON("/comment", nil).AssertOK()
	toasts := notifications.ToastsInHeader(res.Header)
	if len(toasts) != 1 || !strings.HasPrefix(toasts[0]["id"].(string), "inertiaui-inbox-") {
		t.Errorf("the recipient's own request toasts %v, want the notification's toast", toasts)
	}
	res = as.WithHeader(notifications.HeaderToasts, "").PostJSON("/comment", nil).AssertOK()
	if toasts := notifications.ToastsInHeader(res.Header); len(toasts) != 0 {
		t.Errorf("a throttled notification toasts %v", toasts)
	}
	if arrived := broadcasts.Named("inertiaui.inbox.arrived"); len(arrived) != 1 {
		t.Errorf("broadcast %d arrivals, want only the first", len(arrived))
	}
	if items := notificationstest.Messages(t, ctx, &user); len(items) != 2 {
		t.Errorf("the throttle stored %d notifications, want both", len(items))
	}

	// A muted thread stores nothing, unless the notification mentions the user.
	thread := notifications.Message{ID: str.UUID(), Title: "Thread started", Group: "thread:1"}
	send(t, ctx, &user, thread)
	body(t, client.ActingAs(&user).PostJSON(prefix+"/"+thread.ID+"/mute", nil), http.StatusOK)
	send(t, ctx, &user, notifications.Message{Title: "Muted reply", Group: "thread:1"})
	send(t, ctx, &user, notifications.Message{Title: "Mention", Group: "thread:1", Mention: true})
	notificationstest.AssertInboxMessageMissing(t, ctx, &user, "Muted reply")
	notificationstest.AssertInboxMessage(t, ctx, &user, "Mention")

	// A category the user turned off stores nothing, but a locked one always reaches them.
	body(t, client.ActingAs(&user).PostJSON(prefix+"/preferences", map[string]any{
		"preferences": map[string]any{"billing": map[string]bool{"inbox": false, "mail": true}},
	}), http.StatusOK)
	send(t, ctx, &user, notifications.Message{Title: "Invoice paid", Category: "billing"})
	send(t, ctx, &user, notifications.Message{Title: "New sign-in", Category: "security"})
	notificationstest.AssertInboxMessageMissing(t, ctx, &user, "Invoice paid")
	notificationstest.AssertInboxMessage(t, ctx, &user, "New sign-in")

	decision, err := notifications.Decide(ctx, &user, notifications.Message{Title: "Invoice paid", Category: "billing"}, "mail")
	if err != nil || decision != notifications.DecisionSend {
		t.Errorf("Decide for mail gives %q, %v, want send", decision, err)
	}
	body(t, client.ActingAs(&user).PostJSON(prefix+"/preferences", map[string]any{"channels": map[string]bool{"mail": false}}), http.StatusOK)
	decision, err = notifications.Decide(ctx, &user, notifications.Message{Title: "Invoice paid", Category: "billing"}, "mail")
	if err != nil || decision != notifications.DecisionDisabled {
		t.Errorf("Decide for mail turned off gives %q, %v, want disabled", decision, err)
	}
	decision, err = notifications.Decide(ctx, &user, notifications.Message{Title: "New sign-in", Category: "security"}, "mail")
	if err != nil || decision != notifications.DecisionSend {
		t.Errorf("Decide for a locked category with mail turned off gives %q, %v, want send", decision, err)
	}
	if _, err := notifications.Decide(ctx, &user, notifications.Message{Title: "x", Once: "x"}, "mail"); err == nil {
		t.Error("Decide accepted a once key without the message's ID")
	}
}

func TestASessionLoginReceivesTheToastOfItsOwnNotification(t *testing.T) {
	// The application's auth.Session middleware runs after the package's toast middleware, as in a
	// Laravel Go application, so the delivery finds the signed-in user in its own context.
	client := newClient(t, func(route *routing.Router) {
		route.Post("/login/{id}", func(r *web.Request) *web.Response {
			user, err := model.Find[User](r, r.PathValue("id"))
			if err != nil {
				return web.Fail(err)
			}
			if err := auth.Login(r, &user, false); err != nil {
				return web.Fail(err)
			}

			return web.NoContent()
		})
		route.Post("/deploy", func(r *web.Request) *web.Response {
			message := notifications.Message{Title: "Deployed", Toast: notifications.ToastSuccess}
			if err := notification.Send(r, sent{message}, auth.User[User](r)); err != nil {
				return web.Fail(err)
			}

			return web.JSON(map[string]bool{"deployed": true})
		})
	})
	user := newUser(t, client, "taylor")

	client.Post("/login/"+strconv.FormatInt(user.ID, 10), nil).AssertNoContent()
	res := client.WithHeader(notifications.HeaderToasts, "").PostJSON("/deploy", nil).AssertOK()
	toasts := notifications.ToastsInHeader(res.Header)
	if len(toasts) != 1 || toasts[0]["title"] != "Deployed" {
		t.Errorf("the signed-in recipient's request toasts %v, want the notification's toast", toasts)
	}
}

func TestOnceKeysClaimEveryChannelOnce(t *testing.T) {
	client := newClient(t, nil)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	message := notifications.Message{ID: str.UUID(), Title: "Welcome", Once: "welcome"}

	for i, want := range []notifications.Decision{notifications.DecisionSend, notifications.DecisionDisabled} {
		decision, err := notifications.Decide(ctx, &user, message, "mail")
		if err != nil || decision != want {
			t.Errorf("Decide %d gives %q, %v, want %q", i, decision, err, want)
		}
		send(t, ctx, &user, message)
		message.ID = str.UUID()
	}
	if items := notificationstest.Messages(t, ctx, &user); len(items) != 1 {
		t.Errorf("the once key stored %d notifications, want 1", len(items))
	}
}

func TestNotificationstestFailsOnTheWrongNotifications(t *testing.T) {
	client := newClient(t, nil)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	send(t, ctx, &user, notifications.Message{Title: "Invoice paid"})

	for name, assert := range map[string]func(t testing.TB){
		"a missing title":           func(t testing.TB) { notificationstest.AssertInboxMessage(t, ctx, &user, "Payment failed") },
		"a title that's there":      func(t testing.TB) { notificationstest.AssertInboxMessageMissing(t, ctx, &user, "Invoice paid") },
		"no notifications":          func(t testing.TB) { notificationstest.AssertNoInboxMessages(t, ctx, &user) },
		"an unread notification":    func(t testing.TB) { notificationstest.AssertMarkedRead(t, ctx, &user) },
		"an unarchived title":       func(t testing.TB) { notificationstest.AssertArchived(t, ctx, &user, "Invoice paid") },
		"unread with a wrong title": func(t testing.TB) { notificationstest.AssertMarkedUnread(t, ctx, &user, "Payment failed") },
	} {
		recorder := &failures{TB: t}
		assert(recorder)
		if !recorder.failed {
			t.Errorf("an assertion on %s passed", name)
		}
	}
	notificationstest.AssertMarkedUnread(t, ctx, &user)
}

// failures records whether an assertion failed, without failing the test.
type failures struct {
	testing.TB
	failed bool
}

func (f *failures) Errorf(string, ...any) { f.failed = true }
func (f *failures) Fatalf(string, ...any) { f.failed = true }
func (f *failures) Helper()               {}

func deleteNotifications(t *testing.T, ctx context.Context) {
	t.Helper()

	if _, err := db.Table("iun_items").Delete(ctx); err != nil {
		t.Fatal(err)
	}
}
