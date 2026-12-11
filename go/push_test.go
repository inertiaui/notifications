package notifications_test

import (
	"cmp"
	"context"
	"errors"
	"net/http"
	"net/url"
	"os"
	"reflect"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"go.laravel.com/auth"
	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/model"
	"go.laravel.com/routing"
	"go.laravel.com/web"
	"go.laravel.com/webtest"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
)

// pushService stands in for the push services of the browsers. It answers each push with the
// status of its endpoint's path, or 201. A status of -1 is a push service it can't reach.
type pushService struct {
	mu       sync.Mutex
	pushes   []notifications.PushRequest
	statuses map[string]int
	// during runs while a push is on its way, before the push service answers.
	during func(push notifications.PushRequest)
}

func (s *pushService) Post(_ context.Context, push notifications.PushRequest) (notifications.PushResponse, error) {
	if s.during != nil {
		s.during(push)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.pushes = append(s.pushes, push)
	status := cmp.Or(s.statuses[push.Endpoint.Path], http.StatusCreated)
	if status < 0 {
		return notifications.PushResponse{}, errors.New("connection refused")
	}
	if status >= 300 {
		return notifications.PushResponse{Status: status, Reason: http.StatusText(status)}, nil
	}

	return notifications.PushResponse{Status: status}, nil
}

func (s *pushService) sent() []notifications.PushRequest {
	s.mu.Lock()
	defer s.mu.Unlock()

	return append([]notifications.PushRequest(nil), s.pushes...)
}

// pushClient returns a test client of an application that sends pushes to the returned push
// service.
func pushClient(t *testing.T, routes func(route *routing.Router), configure ...func(cfg *notifications.Config)) (*laraveltest.Client, *pushService) {
	t.Helper()

	service := &pushService{statuses: map[string]int{}}
	enable := func(cfg *notifications.Config) {
		cfg.Push.Enabled = true
		cfg.Push.Transport = service
	}

	return newClient(t, routes, append([]func(cfg *notifications.Config){enable}, configure...)...), service
}

// subscription is a browser's push subscription at the endpoint path, with the keys of the
// browser of RFC 8291's example, which notifications.OpenPush decrypts.
func subscription(path string) map[string]any {
	return map[string]any{
		"endpoint": "https://fcm.googleapis.com/fcm/send/" + path,
		"keys": map[string]any{
			"p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
			"auth":   "BTBZMqHH6r4Tts7J_aSIgg",
		},
	}
}

// subscribe subscribes the browser of client at the endpoint path.
func subscribe(t *testing.T, client *laraveltest.Client, path string) {
	t.Helper()

	res := client.PostJSON(prefix+"/push/subscribe", subscription(path))
	if got := body(t, res, http.StatusOK); got["subscribed"] != true {
		t.Fatalf("subscribing gives %v", got)
	}
	res.AssertCookiePresent(notifications.PushDeviceCookie)
}

// devicesOf returns the user's devices.
func devicesOf(t *testing.T, ctx context.Context, user *User) []notifications.PushDevice {
	t.Helper()

	devices, err := notifications.PushDevicesOf(ctx, user)
	if err != nil {
		t.Fatal(err)
	}

	return devices
}

// messageID returns the ID of the user's notification with this title.
func messageID(t *testing.T, ctx context.Context, user *User, title string) string {
	t.Helper()

	for _, message := range notificationstest.Messages(t, ctx, user) {
		if message["title"] == title {
			return message["id"].(string)
		}
	}
	t.Fatalf("the user has no notification titled %q", title)

	return ""
}

// pushedPayload decrypts a push and returns the notification it shows.
func pushedPayload(t *testing.T, push notifications.PushRequest) map[string]any {
	t.Helper()

	payload := decode(t, notifications.OpenPush(t, push.Body))
	if payload["web_push"] != float64(8030) || payload["mutable"] != true {
		t.Errorf("the push isn't Declarative Web Push: %v", payload)
	}

	return payload["notification"].(map[string]any)
}

// sharedPush returns the push field of the shared prop on a page.
func sharedPush(t *testing.T, client *laraveltest.Client) any {
	t.Helper()

	page := decode(t, []byte(inertiaClient(client).Get("/dashboard").AssertOK().Body))

	return page["props"].(map[string]any)[notifications.Prop].(map[string]any)["push"]
}

func TestPushStaysOffUntilItIsEnabled(t *testing.T) {
	client := newClient(t, pageRoutes)
	user := newUser(t, client, "taylor")
	as := client.ActingAs(&user)

	for _, path := range []string{"/push/subscribe", "/push/unsubscribe", "/push/devices/1/delete"} {
		body(t, as.PostJSON(prefix+path, subscription("one")), http.StatusNotFound)
	}
	body(t, as.GetJSON(prefix+"/push/devices"), http.StatusNotFound)
	client.Get(prefix + "/push/worker.js").AssertNotFound()
	if push := sharedPush(t, as); push != nil {
		t.Errorf("the shared prop's push is %v, want null", push)
	}
	if devices := devicesOf(t, client.Context(), &user); devices != nil {
		t.Errorf("the user has devices %v", devices)
	}
	for _, command := range []string{"check-push", "test-push 1", "send-pushes"} {
		client.Command("inertia-notifications:" + command).AssertFailed().AssertErrorOutputContains("Web Push is not enabled.")
	}
	if _, err := notifications.Decide(client.Context(), &user, notifications.Message{Title: "Hello"}, "push"); err == nil {
		t.Error("Decide decides for the push channel, which the inbox channel queues")
	}
}

func TestThePushFieldOfTheSharedPropMatchesTheFixture(t *testing.T) {
	client, _ := pushClient(t, pageRoutes)
	user := newUser(t, client, "taylor")
	as := client.ActingAs(&user)
	if push := sharedPush(t, as).(map[string]any); push["subscribed"] != false {
		t.Errorf("before subscribing, the push field is %v", push)
	}
	subscribe(t, as, "one")

	push := sharedPush(t, as).(map[string]any)
	key, _ := push["publicKey"].(string)
	worker, _ := push["worker"].(string)
	if len(key) != 87 || strings.ContainsAny(key, "+/=") {
		t.Errorf("the public key %q isn't a 65-byte key in unpadded base64url", key)
	}
	version := regexp.MustCompile(`\?v=[0-9a-f]{16}$`)
	if !version.MatchString(worker) {
		t.Errorf("the worker URL %q has no version", worker)
	}
	push["publicKey"], push["worker"] = "vapid-public-key", version.ReplaceAllString(worker, "?v=worker-version")
	want := fixture(t, "inbox.json")["shared"].(map[string]any)["push"]
	if !reflect.DeepEqual(push, want) {
		t.Errorf("the push field is\n%v\nwant\n%v", push, want)
	}

	// Another user on the same browser has no device on it.
	other := newUser(t, client, "abigail")
	if push := sharedPush(t, client.ActingAs(&other)).(map[string]any); push["subscribed"] != false {
		t.Errorf("another user's push field is %v", push)
	}

	// Browsers fetch the service worker without a session, and check it for updates.
	script, err := os.ReadFile("../resources/push/worker.js")
	if err != nil {
		t.Fatal(err)
	}
	served := client.NewBrowser().Get(worker).AssertOK().
		AssertHeader("Content-Type", "text/javascript; charset=utf-8").
		AssertHeader("Cache-Control", "no-cache")
	if served.Body != string(script) {
		t.Error("the service worker isn't the one Laravel PHP and Laravel Rust serve")
	}
}

func TestSubscriptionsAreCheckedAsOnLaravelPHPAndLaravelRust(t *testing.T) {
	client, _ := pushClient(t, nil)
	user := newUser(t, client, "taylor")
	as := client.ActingAs(&user)

	for _, path := range []string{"/push/subscribe", "/push/unsubscribe", "/push/devices/1/delete"} {
		client.PostJSON(prefix+path, subscription("one")).AssertUnauthorized()
	}
	client.GetJSON(prefix + "/push/devices").AssertUnauthorized()
	body(t, as.PostBody(prefix+"/push/subscribe", "text/plain", []byte(`{}`)), http.StatusUnsupportedMediaType)

	with := func(change func(s map[string]any)) map[string]any {
		s := subscription("one")
		change(s)

		return s
	}
	keys := func(s map[string]any) map[string]any { return s["keys"].(map[string]any) }
	for _, invalid := range []struct {
		field string
		input map[string]any
	}{
		{"request", with(func(s map[string]any) { delete(s, "endpoint") })},
		{"request", with(func(s map[string]any) { delete(s, "keys") })},
		{"keys", with(func(s map[string]any) { delete(keys(s), "p256dh") })},
		{"keys", with(func(s map[string]any) { delete(keys(s), "auth") })},
		{"endpoint", with(func(s map[string]any) { s["endpoint"] = "http://fcm.googleapis.com/fcm/send/one" })},
		{"endpoint", with(func(s map[string]any) { s["endpoint"] = "https://push.attacker.test/one" })},
		{"endpoint", with(func(s map[string]any) { s["endpoint"] = "https://fcm.googleapis.com.attacker.test/one" })},
		{"endpoint", with(func(s map[string]any) { s["endpoint"] = "https://fcm.googleapis.com/" + strings.Repeat("a", 2048) })},
		{"expirationTime", with(func(s map[string]any) { s["expirationTime"] = 253402214400000 })},
		{"expirationTime", with(func(s map[string]any) { s["expirationTime"] = -1 })},
		{"keys.p256dh", with(func(s map[string]any) { keys(s)["p256dh"] = "not a key" })},
		{"keys.p256dh", with(func(s map[string]any) { keys(s)["p256dh"] = "B" + strings.Repeat("A", 86) })},
		{"keys.auth", with(func(s map[string]any) { keys(s)["auth"] = "BTBZMqHH6r4Tts7J_aSI" })},
	} {
		got := body(t, as.PostJSON(prefix+"/push/subscribe", invalid.input), http.StatusUnprocessableEntity)
		if errors, _ := got["errors"].(map[string]any); errors[invalid.field] == nil {
			t.Errorf("%v gives %v, want an error for %s", invalid.input, got, invalid.field)
		}
	}
	body(t, as.PostJSON(prefix+"/push/unsubscribe", map[string]any{}), http.StatusUnprocessableEntity)
	if devices := devicesOf(t, client.Context(), &user); len(devices) != 0 {
		t.Fatalf("an invalid subscription saves %v", devices)
	}

	// A key pasted with padding, whitespace or standard base64 still subscribes.
	padded := with(func(s map[string]any) { keys(s)["auth"] = " BTBZMqHH6r4Tts7J/aSIgg==\n" })
	body(t, as.PostJSON(prefix+"/push/subscribe", padded), http.StatusOK)
	if devices := devicesOf(t, client.Context(), &user); len(devices) != 1 {
		t.Errorf("the user has %d devices, want 1", len(devices))
	}
}

func TestDevicesMoveBetweenUsersAndRemovedDevicesStayRemoved(t *testing.T) {
	client, _ := pushClient(t, nil)
	client.TravelTo(fifteenth)
	ctx := client.Context()
	first, second := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	laptop := client.WithHeader("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5) AppleWebKit/537.36 Chrome/126.0 Safari/537.36")

	subscribe(t, laptop.ActingAs(&first), "one")
	// The same browser has one endpoint, so a second user who subscribes on it takes the device over.
	subscribe(t, laptop.ActingAs(&second), "one")
	if len(devicesOf(t, ctx, &first)) != 0 || len(devicesOf(t, ctx, &second)) != 1 {
		t.Fatal("the device stays with the first user")
	}

	client.Travel(time.Minute)
	phone := client.NewBrowser().ActingAs(&second).
		WithHeader("User-Agent", "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 FxiOS/127.0 Mobile/15E148 Safari/605.1.15")
	subscribe(t, phone, "two")
	listed := body(t, phone.GetJSON(prefix+"/push/devices"), http.StatusOK)
	want := map[string]any{"devices": []any{
		map[string]any{"id": listed["devices"].([]any)[0].(map[string]any)["id"], "browser": "Firefox", "platform": "iOS", "activeAt": "2026-11-15T10:01:00+00:00", "current": true},
		map[string]any{"id": listed["devices"].([]any)[1].(map[string]any)["id"], "browser": "Chrome", "platform": "macOS", "activeAt": "2026-11-15T10:00:00+00:00", "current": false},
	}}
	if !reflect.DeepEqual(listed, want) {
		t.Errorf("the devices are\n%v\nwant\n%v", listed, want)
	}
	laptopDevice := int64(listed["devices"].([]any)[1].(map[string]any)["id"].(float64))
	if devices := devicesOf(t, ctx, &second); len(devices) != 2 || devices[0].Browser != "Firefox" || devices[0].Current {
		t.Errorf("outside a request, the devices are %v", devices)
	}

	// A browser that subscribes again replaces the device of its cookie.
	subscribe(t, phone, "three")
	if devices := devicesOf(t, ctx, &second); len(devices) != 2 {
		t.Errorf("after the phone's new subscription, the user has %d devices, want 2", len(devices))
	}
	unsubscribed := phone.PostJSON(prefix+"/push/unsubscribe", map[string]any{"endpoint": "https://fcm.googleapis.com/fcm/send/three"})
	if got := body(t, unsubscribed, http.StatusOK); got["subscribed"] != false {
		t.Errorf("unsubscribing gives %v", got)
	}
	unsubscribed.AssertCookieExpired(notifications.PushDeviceCookie)

	// Users remove only their own devices.
	path := prefix + "/push/devices/" + strconv.FormatInt(laptopDevice, 10) + "/delete"
	body(t, client.ActingAs(&first).PostJSON(path, nil), http.StatusOK)
	body(t, phone.PostBody(path, "text/plain", nil), http.StatusUnsupportedMediaType)
	body(t, phone.PostJSON(prefix+"/push/devices/laptop/delete", nil), http.StatusNotFound)
	if len(devicesOf(t, ctx, &second)) != 1 {
		t.Fatal("another user removes the device")
	}
	if got := body(t, phone.PostJSON(path, nil), http.StatusOK); got["removed"] != true {
		t.Errorf("removing the device gives %v", got)
	}

	// The removed laptop saves its subscription again on its next page, which brings nothing back.
	refresh := subscription("one")
	refresh["refresh"] = true
	refreshed := laptop.ActingAs(&second).PostJSON(prefix+"/push/subscribe", refresh)
	if got := body(t, refreshed, http.StatusOK); got["subscribed"] != false {
		t.Errorf("refreshing a removed device gives %v", got)
	}
	refreshed.AssertCookieExpired(notifications.PushDeviceCookie)
	if devices := devicesOf(t, ctx, &second); len(devices) != 0 {
		t.Errorf("a refresh brings back %v", devices)
	}

	// A user keeps the 20 devices that were active most recently.
	for i := range 21 {
		client.Travel(time.Second)
		subscribe(t, client.NewBrowser().ActingAs(&first), "device-"+strconv.Itoa(i))
	}
	if devices := devicesOf(t, ctx, &first); len(devices) != 20 {
		t.Errorf("the user has %d devices, want 20", len(devices))
	}
	oldest, err := db.Table("inertiaui_push_devices").WhereEq("endpoint", "https://fcm.googleapis.com/fcm/send/device-0").Exists(ctx)
	if err != nil || oldest {
		t.Errorf("the device that was active the longest ago stays: %v", err)
	}

	if err := notifications.RemovePushDevice(ctx, &first, devicesOf(t, ctx, &first)[0].ID); err != nil {
		t.Fatal(err)
	}
	if devices := devicesOf(t, ctx, &first); len(devices) != 19 {
		t.Errorf("after RemovePushDevice, the user has %d devices, want 19", len(devices))
	}
}

// sessionRoutes signs users in and out of the session, as an application's login and logout
// routes do.
func sessionRoutes(route *routing.Router) {
	route.Post("/login/{user}", func(r *web.Request) *web.Response {
		id, _ := r.PathInt("user")
		user, err := model.Find[User](r, id)
		if err != nil {
			return web.Fail(err)
		}
		if r.FormValue("password") != user.Password {
			return web.Text("These credentials do not match our records.").WithStatus(http.StatusUnprocessableEntity)
		}
		if err := auth.Login(r, &user, false); err != nil {
			return web.Fail(err)
		}

		return web.NoContent()
	})
	route.Post("/logout", func(r *web.Request) *web.Response {
		if err := auth.Logout(r); err != nil {
			return web.Fail(err)
		}

		return web.Redirect("/").WithCookie(&http.Cookie{Name: "theme", Value: "dark", Path: "/"})
	})
}

func TestTheDeviceFollowsTheUserWhoSignsIn(t *testing.T) {
	client, _ := pushClient(t, sessionRoutes)
	ctx := client.Context()
	alice, bob := newUser(t, client, "alice"), newUser(t, client, "bob")
	signIn := func(user User, password string) *webtest.Response {
		return client.Post("/login/"+strconv.FormatInt(user.ID, 10), url.Values{"password": {password}})
	}

	signIn(alice, "secret").AssertNoContent().AssertCookieMissing(notifications.PushDeviceCookie)
	subscribe(t, client, "shared")
	if len(devicesOf(t, ctx, &alice)) != 1 {
		t.Fatal("the signed-in user has no device")
	}

	// A failed sign-in, and the same user signing in again, keep the device.
	signIn(bob, "wrong").AssertStatus(http.StatusUnprocessableEntity).AssertCookieMissing(notifications.PushDeviceCookie)
	signIn(alice, "secret").AssertNoContent().AssertCookieMissing(notifications.PushDeviceCookie)
	if len(devicesOf(t, ctx, &alice)) != 1 {
		t.Fatal("the device is removed without a change of user")
	}

	// Another user on the same computer doesn't receive the previous user's pushes.
	signIn(bob, "secret").AssertNoContent().AssertCookieExpired(notifications.PushDeviceCookie)
	if len(devicesOf(t, ctx, &alice)) != 0 {
		t.Fatal("the previous user keeps the device of a shared computer")
	}
	subscribe(t, client, "shared")
	if len(devicesOf(t, ctx, &bob)) != 1 {
		t.Fatal("the user who signed in has no device")
	}

	// Signing out removes the device and keeps the rest of the response.
	client.WithoutRedirects().Post("/logout", nil).
		AssertRedirect("/").
		AssertCookie("theme", "dark").
		AssertCookieExpired(notifications.PushDeviceCookie)
	if len(devicesOf(t, ctx, &bob)) != 0 {
		t.Fatal("the signed-out user keeps the device")
	}

	// Without a device cookie, signing in and out sets none.
	signIn(alice, "secret").AssertNoContent().AssertCookieMissing(notifications.PushDeviceCookie)
	client.WithoutRedirects().Post("/logout", nil).AssertCookieMissing(notifications.PushDeviceCookie)
}

// queued returns the pushes in inertiaui_push_jobs that are still to be sent, and the receipts of
// those that were sent or dropped.
func queued(t *testing.T, ctx context.Context) (pending, receipts int) {
	t.Helper()

	pending, err := db.Table("inertiaui_push_jobs").WhereNotNull("payload").Count(ctx)
	if err != nil {
		t.Fatal(err)
	}
	receipts, err = db.Table("inertiaui_push_jobs").WhereNull("payload").Count(ctx)
	if err != nil {
		t.Fatal(err)
	}

	return pending, receipts
}

func TestInboxNotificationsArePushedOnceToEveryDevice(t *testing.T) {
	client, service := pushClient(t, nil)
	client.TravelTo(fifteenth)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	subscribe(t, client.ActingAs(&user), "laptop")
	subscribe(t, client.NewBrowser().ActingAs(&user), "phone")

	send(t, ctx, &user, notifications.Message{
		Title: "Invoice INV-7 paid", Body: "Paid by card.", Push: true,
		Actor: &notifications.Actor{Name: "Sophie", Avatar: "https://acme.test/avatars/sophie.png"},
	})
	send(t, ctx, &user, notifications.Message{Title: "Not pushed"})
	if pending, receipts := queued(t, ctx); pending != 1 || receipts != 0 || len(service.sent()) != 0 {
		t.Fatalf("%d pushes are queued and %d sent, want 1 queued and none sent", pending, len(service.sent()))
	}

	client.Command("inertia-notifications:send-pushes").AssertSuccessful().AssertOutputContains("2/2 devices accepted a push.")
	pushes := service.sent()
	if len(pushes) != 2 {
		t.Fatalf("%d pushes are sent, want 2", len(pushes))
	}
	id := messageID(t, ctx, &user, "Invoice INV-7 paid")
	for _, push := range pushes {
		if !strings.HasPrefix(push.Authorization, "vapid t=") || push.TTL != 24*time.Hour || len(push.Topic) != 22 || push.Endpoint.Host != "fcm.googleapis.com" {
			t.Errorf("the push to %s has the Authorization %q, the TTL %s and the Topic %q", push.Endpoint, push.Authorization, push.TTL, push.Topic)
		}
		want := map[string]any{
			"title": "Invoice INV-7 paid", "body": "Paid by card.", "navigate": "http://localhost" + prefix + "/" + id + "/open",
			"tag": "inertiaui-inbox-" + id, "icon": "https://acme.test/avatars/sophie.png", "silent": false, "dir": "auto",
			"timestamp": float64(fifteenth.UnixMilli()), "data": map[string]any{"id": id},
		}
		if got := pushedPayload(t, push); !reflect.DeepEqual(got, want) {
			t.Errorf("the push shows\n%v\nwant\n%v", got, want)
		}
	}

	// The job stays as the delivery's receipt, so the push goes out once.
	client.Command("inertia-notifications:send-pushes").AssertSuccessful().AssertOutputContains("0/0 devices accepted a push.")
	if pending, receipts := queued(t, ctx); pending != 0 || receipts != 1 || len(service.sent()) != 2 {
		t.Errorf("after a second run, %d pushes are queued, %d receipts are kept and %d pushes are sent", pending, receipts, len(service.sent()))
	}

	// A recipient without devices keeps a receipt only.
	other := newUser(t, client, "abigail")
	send(t, ctx, &other, notifications.Message{Title: "Welcome", Push: true})
	if pending, receipts := queued(t, ctx); pending != 0 || receipts != 2 {
		t.Errorf("for a user without devices, %d pushes are queued and %d receipts are kept", pending, receipts)
	}
}

func TestQuietThrottledAndUnwantedNotificationsAreNotPushed(t *testing.T) {
	client, _ := pushClient(t, nil, func(cfg *notifications.Config) {
		cfg.Preferences.Categories = []notifications.Category{
			{Key: "billing", Label: "Billing"}, {Key: "comments", Label: "Comments"}, {Key: "product", Label: "Product updates"},
		}
		cfg.Preferences.Pause.Enabled = true
		cfg.Throttle = map[string]notifications.Throttle{"comments": {Limit: 1, Per: time.Hour}}
	})
	client.TravelTo(fifteenth)
	ctx := client.Context()
	pushes := notificationstest.FakePush(t, client)
	user := newUser(t, client, "taylor")
	notificationstest.CreatePushDevice(t, ctx, &user)

	send(t, ctx, &user, notifications.Message{Title: "First comment", Category: "comments", Push: true})
	send(t, ctx, &user, notifications.Message{Title: "Second comment", Category: "comments", Push: true})
	if _, err := notifications.UpdatePreferences(ctx, &user, notifications.PreferenceChange{
		Categories: map[string]map[string]bool{"product": {"push": false}},
	}); err != nil {
		t.Fatal(err)
	}
	send(t, ctx, &user, notifications.Message{Title: "Release notes", Category: "product", Push: true})
	if err := notifications.Pause(ctx, &user, fifteenth.Add(time.Hour)); err != nil {
		t.Fatal(err)
	}
	send(t, ctx, &user, notifications.Message{Title: "Invoice paid", Category: "billing", Push: true})

	pushes.AssertPushed(&user, "First comment")
	for _, title := range []string{"Second comment", "Release notes", "Invoice paid"} {
		pushes.AssertNotPushed(&user, title)
	}
	if pushed := pushes.Pushed(&user); len(pushed) != 1 {
		t.Errorf("%d pushes reached the user, want 1", len(pushed))
	}
	if pending, _ := queued(t, ctx); pending != 0 {
		t.Errorf("%d pushes wait in the queue", pending)
	}
}

func TestPushesThatWaitForAReadAreDroppedOnceRead(t *testing.T) {
	client, service := pushClient(t, nil)
	client.TravelTo(fifteenth)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	as := client.ActingAs(&user)
	subscribe(t, as, "laptop")

	wait := func(title string) notifications.Message {
		return notifications.Message{Title: title, Push: true, UnlessReadWithin: 5 * time.Minute, WaitingChannels: []string{"push"}}
	}
	send(t, ctx, &user, wait("Still unread"))
	send(t, ctx, &user, wait("Read in time"))
	send(t, ctx, &user, notifications.Message{Key: "build", Title: "Build started", Push: true, UnlessReadWithin: 5 * time.Minute, WaitingChannels: []string{"push"}})
	send(t, ctx, &user, notifications.Message{Key: "build", Title: "Build finished", Push: true, UnlessReadWithin: 5 * time.Minute, WaitingChannels: []string{"push"}})
	body(t, as.PostJSON(prefix+"/"+messageID(t, ctx, &user, "Read in time")+"/read", nil), http.StatusOK)

	client.Travel(4 * time.Minute)
	client.Command("inertia-notifications:send-pushes").AssertSuccessful()
	if len(service.sent()) != 0 {
		t.Fatal("a push goes out before its wait ends")
	}

	// A notification that was read, or that a later delivery replaced, is dropped.
	client.Travel(time.Minute)
	client.Command("inertia-notifications:send-pushes").AssertSuccessful().AssertOutputContains("2/2 devices accepted a push.")
	var titles []string
	for _, push := range service.sent() {
		titles = append(titles, pushedPayload(t, push)["title"].(string))
	}
	if !reflect.DeepEqual(titles, []string{"Still unread", "Build finished"}) {
		t.Errorf("the pushes are %v", titles)
	}
	if pending, receipts := queued(t, ctx); pending != 0 || receipts != 4 {
		t.Errorf("%d pushes wait and %d receipts are kept, want none and 4", pending, receipts)
	}
}

func TestThePushOfAUserWhoWasDeletedIsDropped(t *testing.T) {
	client, service := pushClient(t, nil)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	subscribe(t, client.ActingAs(&user), "laptop")
	send(t, ctx, &user, notifications.Message{Title: "Invoice paid", Push: true})
	if _, err := db.Table("users").WhereEq("id", user.ID).Delete(ctx); err != nil {
		t.Fatal(err)
	}

	client.Command("inertia-notifications:send-pushes").AssertSuccessful()
	if len(service.sent()) != 0 {
		t.Error("the push of a deleted user went out")
	}
	if pending, receipts := queued(t, ctx); pending != 0 || receipts != 1 {
		t.Errorf("%d pushes wait and %d receipts are kept, want none and 1", pending, receipts)
	}
}

func TestTwoRunsNeverSendAPushTwice(t *testing.T) {
	client, service := pushClient(t, nil)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	subscribe(t, client.ActingAs(&user), "laptop")
	send(t, ctx, &user, notifications.Message{Title: "Invoice paid", Push: true})

	// A second run that starts while the first one sends finds the push leased.
	var started atomic.Bool
	service.during = func(notifications.PushRequest) {
		if started.CompareAndSwap(false, true) {
			client.Command("inertia-notifications:send-pushes").AssertSuccessful().AssertOutputContains("0/0 devices accepted a push.")
		}
	}
	client.Command("inertia-notifications:send-pushes").AssertSuccessful().AssertOutputContains("1/1 devices accepted a push.")
	if len(service.sent()) != 1 {
		t.Fatalf("%d pushes are sent, want 1", len(service.sent()))
	}

	// A run that stopped halfway holds its lease for two minutes, and then another run sends the push.
	send(t, ctx, &user, notifications.Message{Title: "Payment failed", Push: true})
	lease := client.Context()
	if _, err := db.Table("inertiaui_push_jobs").WhereNotNull("payload").Update(lease, db.Values{
		"lease_until": time.Now().Add(2 * time.Minute).Unix(), "attempts": 1,
	}); err != nil {
		t.Fatal(err)
	}
	client.Command("inertia-notifications:send-pushes").AssertSuccessful()
	if len(service.sent()) != 1 {
		t.Fatal("a leased push is sent")
	}
	client.Travel(2*time.Minute + time.Second)
	client.Command("inertia-notifications:send-pushes").AssertSuccessful().AssertOutputContains("1/1 devices accepted a push.")
	if pushes := service.sent(); len(pushes) != 2 || pushedPayload(t, pushes[1])["title"] != "Payment failed" {
		t.Errorf("after the lease ends, the pushes are %d", len(pushes))
	}
	attempts, err := db.Table("inertiaui_push_jobs").Max[int64](ctx, "attempts")
	if err != nil || attempts != 2 {
		t.Errorf("the push took %v attempts, want 2: %v", attempts, err)
	}
}

func TestDevicesThatArePermanentlyGoneAreRemoved(t *testing.T) {
	client, service := pushClient(t, nil)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	paths := []string{"gone", "missing", "busy", "offline", "ok", "renewed", "rotated", "unlisted"}
	for _, path := range paths {
		subscribe(t, client.NewBrowser().ActingAs(&user), path)
	}
	expired := subscription("expired")
	expired["expirationTime"] = 1
	body(t, client.NewBrowser().ActingAs(&user).PostJSON(prefix+"/push/subscribe", expired), http.StatusOK)
	devices := func() *db.Query { return db.Table("inertiaui_push_devices") }
	if _, err := devices().WhereEq("endpoint", "https://fcm.googleapis.com/fcm/send/rotated").Update(ctx, db.Values{"vapid_key": "an-older-key"}); err != nil {
		t.Fatal(err)
	}
	if _, err := devices().WhereEq("endpoint", "https://fcm.googleapis.com/fcm/send/unlisted").Update(ctx, db.Values{"endpoint": "https://push.example.test/unlisted"}); err != nil {
		t.Fatal(err)
	}
	service.statuses["/fcm/send/gone"] = http.StatusGone
	service.statuses["/fcm/send/missing"] = http.StatusNotFound
	service.statuses["/fcm/send/busy"] = http.StatusServiceUnavailable
	service.statuses["/fcm/send/offline"] = -1
	service.statuses["/fcm/send/renewed"] = http.StatusGone
	// The browser saves the subscription again while its push service answers, which keeps it.
	service.during = func(push notifications.PushRequest) {
		if push.Endpoint.Path == "/fcm/send/renewed" {
			if _, err := devices().WhereEq("endpoint", push.Endpoint.String()).Update(ctx, db.Values{"revision": db.Raw("revision + 1")}); err != nil {
				t.Error(err)
			}
		}
	}

	client.Command("inertia-notifications:test-push " + strconv.FormatInt(user.ID, 10)).
		AssertFailed().
		AssertOutputContains("  410 Gone").
		AssertOutputContains("  404 Not Found").
		AssertOutputContains("  503 Service Unavailable").
		AssertOutputContains("  Not sent The push service could not be reached: connection refused").
		AssertOutputContains("  Not sent The subscription expired.").
		AssertOutputContains("  Not sent The browser subscribed with another VAPID public key.").
		AssertOutputContains("  Not sent The push service is no longer listed in the push configuration.").
		AssertOutputContains("1/9 devices accepted a push.")
	if len(service.sent()) != 6 {
		t.Errorf("%d pushes are sent, want 6", len(service.sent()))
	}
	left, err := devices().OrderBy("id").Pluck[string](ctx, "endpoint")
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		"https://fcm.googleapis.com/fcm/send/busy", "https://fcm.googleapis.com/fcm/send/offline", "https://fcm.googleapis.com/fcm/send/ok",
		"https://fcm.googleapis.com/fcm/send/renewed", "https://fcm.googleapis.com/fcm/send/rotated",
		"https://push.example.test/unlisted",
	}
	if !reflect.DeepEqual(left, want) {
		t.Errorf("the devices left are\n%v\nwant\n%v", left, want)
	}
}

func TestThePushCommands(t *testing.T) {
	client, _ := pushClient(t, nil)
	user := newUser(t, client, "taylor")

	generated := client.Command("inertia-notifications:vapid --subject=mailto:push@acme.test").AssertSuccessful()
	values := map[string]string{}
	for line := range strings.Lines(generated.Stdout) {
		if name, value, ok := strings.Cut(strings.TrimSpace(line), "="); ok {
			values[name] = value
		}
	}
	if values["VAPID_SUBJECT"] != "mailto:push@acme.test" {
		t.Errorf("the command prints %v", values)
	}
	// The generated keys are one pair that an application starts with.
	pushClient(t, nil, func(cfg *notifications.Config) {
		cfg.Push.PublicKey, cfg.Push.PrivateKey, cfg.Push.Subject = values["VAPID_PUBLIC_KEY"], values["VAPID_PRIVATE_KEY"], values["VAPID_SUBJECT"]
	})
	client.Command("inertia-notifications:vapid --subject=https://acme.test/contact?team=ops&on=call").AssertSuccessful().
		AssertOutputContains("VAPID_SUBJECT='https://acme.test/contact?team=ops&on=call'")
	client.Command("inertia-notifications:vapid --subject=mailto:push@example.com").AssertSuccessful().
		AssertErrorOutputContains("Apple may refuse a VAPID subject on a placeholder domain.")
	for _, subject := range []string{"", "push@acme.test", "http://acme.test"} {
		client.CommandArgs([]string{"inertia-notifications:vapid", "--subject=" + subject}).AssertFailed().
			AssertErrorOutputContains("Provide a mailto: address or https:// URL as the VAPID subject.")
	}

	// Pushes link to APP_URL, which needs HTTPS unless its host is a loopback one.
	insecure := laraveltest.New(t, options(nil, func(cfg *notifications.Config) { cfg.Push.Enabled = true }),
		laraveltest.Env(map[string]string{"DATABASE_URL": cmp.Or(os.Getenv("TEST_DATABASE_URL"), "sqlite::memory:"), "APP_URL": "http://acme.test"}),
		laraveltest.RefreshDatabase,
	)
	insecure.Command("inertia-notifications:check-push").AssertFailed().
		AssertErrorOutputContains("Web Push needs an HTTPS APP_URL, or a loopback one such as http://localhost.")

	subscribe(t, client.ActingAs(&user), "laptop")
	client.Command("inertia-notifications:check-push").AssertSuccessful().
		AssertErrorOutputContains("The VAPID keys and subject are valid.").
		AssertOutputContains("Application origin http://localhost").
		AssertOutputContains("Devices 1 (0 on an older key, 0 expired)").
		AssertOutputContains("Queued pushes 0")

	pushes := notificationstest.FakePush(t, client)
	client.Command("inertia-notifications:test-push " + strconv.FormatInt(user.ID, 10)).AssertSuccessful().
		AssertOutputContains("1/1 devices accepted a push.")
	pushes.AssertPushed(&user, "Test push from localhost")
	other := newUser(t, client, "abigail")
	client.Command("inertia-notifications:test-push " + strconv.FormatInt(other.ID, 10)).AssertFailed().
		AssertErrorOutputContains("This user has no subscribed devices.")

	tasks := client.Command("schedule:list").AssertSuccessful()
	if !strings.Contains(tasks.Stdout, "inertia-notifications:send-pushes") {
		t.Errorf("the schedule is\n%s", tasks.Stdout)
	}
}

func TestFakePushRecordsWhatEachDeviceShows(t *testing.T) {
	client, service := pushClient(t, nil, func(cfg *notifications.Config) {
		cfg.Push.Icon = "https://acme.test/icon.png"
	})
	ctx := client.Context()
	pushes := notificationstest.FakePush(t, client)
	user, other := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	device := notificationstest.CreatePushDevice(t, ctx, &user)
	pushes.AssertNothingPushed()

	send(t, ctx, &user, notifications.Message{
		Title: "Reply from Sophie", Body: "Sounds good.", Push: true, UnlessReadWithin: time.Hour, WaitingChannels: []string{"push"},
		Actor: &notifications.Actor{Name: "Sophie", Avatar: "/avatars/sophie.png"},
	})
	send(t, ctx, &other, notifications.Message{Title: "For another user", Push: true})

	pushed := pushes.Pushed(&user)
	if len(pushed) != 1 || pushed[0]["title"] != "Reply from Sophie" || pushed[0]["body"] != "Sounds good." ||
		pushed[0]["icon"] != "https://acme.test/icon.png" || pushed[0]["device"] != float64(device) {
		t.Errorf("the user's pushes are %v", pushed)
	}
	pushes.AssertNotPushed(&other, "For another user")
	if len(service.sent()) != 0 {
		t.Error("a push reaches a push service while the fake records")
	}

}

func TestFakePushFailsOnTheWrongPushes(t *testing.T) {
	client, _ := pushClient(t, nil)
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	recorder := &failures{TB: t}
	pushes := notificationstest.FakePush(recorder, client)
	notificationstest.CreatePushDevice(t, ctx, &user)
	send(t, ctx, &user, notifications.Message{Title: "Reply from Sophie", Push: true})

	// The applications without push never write, so they don't wait for the test's transaction.
	for name, assert := range map[string]func(){
		"a missing title":        func() { pushes.AssertPushed(&user, "Payment failed") },
		"a pushed title":         func() { pushes.AssertNotPushed(&user, "Reply from Sophie") },
		"a push":                 func() { pushes.AssertNothingPushed() },
		"a second recorder":      func() { notificationstest.FakePush(recorder, client) },
		"an application without": func() { notificationstest.FakePush(recorder, newClient(t, nil)) },
		"a device without push":  func() { notificationstest.CreatePushDevice(recorder, newClient(t, nil).Context(), &user) },
	} {
		recorder.failed = false
		assert()
		if !recorder.failed {
			t.Errorf("an assertion on %s passed", name)
		}
	}
}

func (f *failures) Fatal(...any) { f.failed = true }
