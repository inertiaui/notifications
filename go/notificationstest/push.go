package notificationstest

import (
	"context"
	"encoding/json/v2"
	"testing"

	laravel "go.laravel.com"

	"github.com/inertiaui/notifications/go/internal/recording"
)

// Pushes holds the pushes that an application sent since [FakePush] started recording, in place
// of sending them to push services. Its assertions report to the test passed to FakePush.
type Pushes struct {
	t        testing.TB
	recorded *recording.Pushes
}

// FakePush starts recording the pushes that the application of client sends, instead of sending
// them. Each device that a push would reach records the payload its browser would decrypt.
// While the fake records, a push goes out as soon as its notification is stored, also one that
// waits for a read. FakePush fails the test when the package's Push isn't enabled, or when the
// application already records its pushes.
func FakePush(t testing.TB, client interface{ Context() context.Context }) *Pushes {
	t.Helper()

	recorded := laravel.ServicesOf[*recording.Pushes](client.Context())
	if !recorded.Enabled {
		t.Fatal("notificationstest: FakePush needs Push.Enabled in the package's Config")
	}
	if !recorded.Start() {
		t.Fatal("notificationstest: FakePush was already called for this client: keep the Pushes that call returned")
	}

	return &Pushes{t: t, recorded: recorded}
}

// CreatePushDevice stores a device of the user that receives pushes, such as before the test
// sends the user a notification, and returns the device's ID. The user is a value or a pointer
// of the package's user type.
func CreatePushDevice(t testing.TB, ctx context.Context, user any) int64 {
	t.Helper()

	recorded := laravel.ServicesOf[*recording.Pushes](ctx)
	if recorded.Subscribe == nil {
		t.Fatal("notificationstest: CreatePushDevice needs Push.Enabled in the package's Config")

		return 0
	}
	id, err := recorded.Subscribe(ctx, user)
	if err != nil {
		t.Fatalf("notificationstest: storing a push device: %v", err)
	}

	return id
}

// Pushed returns the notifications of the pushes that reached the user's devices, in the order
// they were sent. Each has the fields of the push's notification, such as "title", "body",
// "navigate", "tag" and "icon", with the ID of the device under "device".
func (p *Pushes) Pushed(user any) []map[string]any {
	p.t.Helper()

	owner, err := p.recorded.Owner(user)
	if err != nil {
		p.t.Fatalf("notificationstest: %v", err)
	}
	var pushed []map[string]any
	for _, push := range p.recorded.List() {
		if push.Owner == owner {
			pushed = append(pushed, p.notification(push))
		}
	}

	return pushed
}

// AssertPushed fails the test unless a push with this title reached one of the user's devices.
func (p *Pushes) AssertPushed(user any, title string) {
	p.t.Helper()

	if pushed := p.Pushed(user); len(matching(pushed, title)) == 0 {
		p.t.Errorf("notificationstest: no push titled %q reached the user's devices. Pushed: %s", title, titles(pushed))
	}
}

// AssertNotPushed fails the test when a push with this title reached one of the user's devices.
func (p *Pushes) AssertNotPushed(user any, title string) {
	p.t.Helper()

	if len(matching(p.Pushed(user), title)) > 0 {
		p.t.Errorf("notificationstest: a push titled %q reached the user's devices", title)
	}
}

// AssertNothingPushed fails the test when any push reached any device.
func (p *Pushes) AssertNothingPushed() {
	p.t.Helper()

	var pushed []map[string]any
	for _, push := range p.recorded.List() {
		pushed = append(pushed, p.notification(push))
	}
	if len(pushed) > 0 {
		p.t.Errorf("notificationstest: expected no pushes. Pushed: %s", titles(pushed))
	}
}

// notification decodes the notification of a recorded push, with its device.
func (p *Pushes) notification(push recording.Push) map[string]any {
	p.t.Helper()

	var payload struct {
		Notification map[string]any `json:"notification"`
	}
	if err := json.Unmarshal(push.Payload, &payload); err != nil {
		p.t.Fatalf("notificationstest: decoding a push: %v", err)
	}
	payload.Notification["device"] = float64(push.Device)

	return payload.Notification
}
