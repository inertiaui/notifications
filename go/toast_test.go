package notifications_test

import (
	"context"
	"net/http"
	"reflect"
	"strings"
	"testing"
	"time"

	"go.laravel.com/inertia"
	"go.laravel.com/laraveltest"
	"go.laravel.com/routing"
	"go.laravel.com/web"
	"go.laravel.com/webtest"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
)

// The scenarios of rust/tests/toasts.rs and the toast fixture that Laravel PHP, Laravel Rust and
// the frontend share.

// fixtureToast is the toast of tests/Fixtures/toasts.json.
func fixtureToast() *notifications.Toast {
	return notifications.Info("Sophie asked to join Acme").
		ID("join-request-7").
		Description("She signed up with sophie@acme.test.").
		Action(notifications.NewAction("View profile").URL("/users/sophie")).
		Action(notifications.NewAction("Copy email").Event("copy-email", map[string]any{"email": "sophie@acme.test"})).
		Action(notifications.NewAction("Approve").Post("/teams/acme/requests/7/approve").Result("Approved")).
		Icon("user-plus").
		Image("https://acme.test/avatars/sophie.jpg").
		Dismissible(false).
		Position(notifications.TopCenter).
		Toaster("teams").
		With(map[string]any{"team": "Acme"}).
		Persistent()
}

// toastRoutes flashes or sends the toast that each test hands over.
func toastRoutes(toasts func(r *web.Request) []*notifications.Toast) func(route *routing.Router) {
	return func(route *routing.Router) {
		route.Get("/page", func(r *web.Request) *web.Response {
			return inertia.Render("Page")
		})
		route.Post("/flash", func(r *web.Request) *web.Response {
			for _, toast := range toasts(r) {
				toast.Flash(r)
			}

			return web.Redirect("/page")
		})
		route.Post("/json", func(r *web.Request) *web.Response {
			for _, toast := range toasts(r) {
				toast.Flash(r)
			}

			return web.JSON(map[string]bool{"saved": true})
		})
		route.Post("/header", func(r *web.Request) *web.Response {
			res := web.JSON(map[string]bool{"copied": true})
			res.Header.Set(notifications.HeaderToasts, `[{"title":"Earlier"},"not a toast"]`)

			return notifications.WithToasts(r, res, toasts(r)...)
		})
	}
}

func inertiaClient(client *laraveltest.Client) *laraveltest.Client {
	return client.WithHeader("X-Inertia", "true").WithHeader("X-Inertia-Version", "")
}

// flashedToasts returns the toasts of an Inertia page's flash data.
func flashedToasts(t *testing.T, res *webtest.Response) []any {
	t.Helper()

	page := decode(t, []byte(res.Body))
	flash, _ := page["flash"].(map[string]any)
	bag, _ := flash["inertiaui"].(map[string]any)
	toasts, _ := bag["toasts"].([]any)

	return toasts
}

func TestTheSharedToastFixtureMatchesAFlashedToast(t *testing.T) {
	client := newClient(t, toastRoutes(func(*web.Request) []*notifications.Toast {
		return []*notifications.Toast{fixtureToast()}
	}))

	toasts := flashedToasts(t, inertiaClient(client).Post("/flash", nil).AssertOK())
	if len(toasts) != 1 {
		t.Fatalf("flashed %v, want one toast", toasts)
	}
	toast := toasts[0].(map[string]any)
	if uuid, _ := toast["uuid"].(string); len(uuid) != 36 {
		t.Errorf("uuid = %v, want a UUID", toast["uuid"])
	}
	toast["uuid"] = "toast-uuid"
	want := fixture(t, "toasts.json")["inertiaui"].(map[string]any)["toasts"].([]any)[0]
	if !reflect.DeepEqual(toast, want) {
		t.Errorf("flashed\n%v\nwant\n%v", toast, want)
	}
}

func TestToastsHaveTheClientsDefaultsAndValidateTheirType(t *testing.T) {
	var toast *notifications.Toast
	client := newClient(t, toastRoutes(func(*web.Request) []*notifications.Toast {
		return []*notifications.Toast{toast}
	}))
	send := func() map[string]any {
		t.Helper()

		toasts := notifications.ToastsInHeader(client.Post("/header", nil).AssertOK().Header)

		return toasts[len(toasts)-1]
	}

	toast = notifications.NewToast("Import")
	plain := send()
	if len(plain) != 3 || plain["title"] != "Import" || plain["type"] != "default" {
		t.Errorf("a plain toast is %v, want its uuid, title and type", plain)
	}
	if again := send(); again["uuid"] != plain["uuid"] {
		t.Error("the same toast sent twice changed its uuid")
	}
	toast = notifications.NewToast("Import")
	if other := send(); other["uuid"] == plain["uuid"] {
		t.Error("two toasts have the same uuid, want each toast's own")
	}

	toast = notifications.NewToast("Import").Type("import-2").WithoutIcon().Progress(0).
		With(map[string]any{"nested": map[string]any{"id": 7}, "role": "member"}).
		With(map[string]any{"role": "owner"}).
		Duration(500 * time.Millisecond).Persistent()
	custom := send()
	want := map[string]any{
		"uuid": custom["uuid"], "title": "Import", "type": "import-2", "icon": false, "progress": float64(0),
		"data": map[string]any{"nested": map[string]any{"id": float64(7)}, "role": "owner"}, "duration": nil,
	}
	if !reflect.DeepEqual(custom, want) {
		t.Errorf("custom toast is %v, want %v", custom, want)
	}

	toast = notifications.NewToast("Import").Persistent().Duration(0).Progress(0.5).WithoutProgress()
	if timed := send(); timed["duration"] != float64(0) || timed["progress"] != nil {
		t.Errorf("Duration(0) after Persistent and WithoutProgress gives %v", timed)
	}

	for _, kind := range []notifications.ToastType{"", "2x", "x\n", "Import", "has_space", "é"} {
		toast = notifications.NewToast("Import").Type(kind)
		if res := client.Post("/header", nil); res.Status != http.StatusInternalServerError {
			t.Errorf("type %q gives status %d, want 500", kind, res.Status)
		}
	}
}

func TestActionsValidateTheirURLAndKeepVisitOptions(t *testing.T) {
	var action *notifications.Action
	client := newClient(t, toastRoutes(func(*web.Request) []*notifications.Toast {
		return []*notifications.Toast{notifications.NewToast("Import").Action(action)}
	}))
	wire := func() (map[string]any, bool) {
		t.Helper()

		res := client.Post("/header", nil)
		if res.Status != http.StatusOK {
			return nil, false
		}
		toasts := notifications.ToastsInHeader(res.Header)

		return toasts[len(toasts)-1]["actions"].([]any)[0].(map[string]any), true
	}

	action = notifications.NewAction("Cancel").Delete("/imports/7", map[string]any{"id": 7}).
		Only("imports").PreserveScroll().PreserveState(false).KeepOpen().AltText("Use Imports")
	got, _ := wire()
	want := map[string]any{
		"label": "Cancel", "href": "/imports/7", "method": "delete", "data": map[string]any{"id": float64(7)},
		"visit":    map[string]any{"only": []any{"imports"}, "preserveScroll": true, "preserveState": false},
		"keepOpen": true, "altText": "Use Imports",
	}
	if !reflect.DeepEqual(got, want) {
		t.Errorf("action is %v, want %v", got, want)
	}

	for name, invalid := range map[string]*notifications.Action{
		"without a URL":           notifications.NewAction("Missing"),
		"external with POST":      notifications.NewAction("Mutate").Post("/").External(),
		"new tab with PUT":        notifications.NewAction("Mutate").Put("/").OpenURLInNewTab(),
		"external before PATCH":   notifications.NewAction("Mutate").External().Patch("/"),
		"new tab before a DELETE": notifications.NewAction("Mutate").OpenURLInNewTab().Delete("/"),
	} {
		action = invalid
		if _, ok := wire(); ok {
			t.Errorf("an action %s was sent, want a failure", name)
		}
	}

	action = notifications.NewAction("Download").URL("/file").External().OpenURLInNewTab()
	if got, _ := wire(); got["external"] != true || got["newTab"] != true || got["method"] != nil {
		t.Errorf("an external download is %v", got)
	}
}

func TestToastsCarryToTheNextPageUnlessTheResponseTakesThemInItsHeader(t *testing.T) {
	client := newClient(t, toastRoutes(func(*web.Request) []*notifications.Toast {
		return []*notifications.Toast{notifications.Success("Saved"), notifications.Info("Synced")}
	}))

	// A JSON endpoint without the header leaves the toasts for the next page.
	res := client.Post("/json", nil).AssertOK()
	if header := res.Header.Get(notifications.HeaderToasts); header != "" {
		t.Errorf("a request that didn't ask for toasts got the header %s", header)
	}
	if titles := toastTitles(flashedToasts(t, inertiaClient(client).Get("/page"))); titles != "Saved,Synced" {
		t.Errorf("the next page shows %q, want Saved,Synced", titles)
	}
	if left := flashedToasts(t, inertiaClient(client).Get("/page")); len(left) > 0 {
		t.Errorf("the page after shows %v again", left)
	}

	// A request that asks for toasts takes them in the header, once.
	res = client.WithHeader(notifications.HeaderToasts, "").Post("/json", nil).AssertOK()
	if titles := toastTitles(anySlice(notifications.ToastsInHeader(res.Header))); titles != "Saved,Synced" {
		t.Errorf("the header holds %q, want Saved,Synced", titles)
	}
	if left := flashedToasts(t, inertiaClient(client).Get("/page")); len(left) > 0 {
		t.Errorf("the next page shows %v, which the header already delivered", left)
	}

	// A redirect leaves them for the page it leads to, even when the request asked for them.
	res = inertiaClient(client).WithHeader(notifications.HeaderToasts, "").Post("/flash", nil).AssertOK()
	if titles := toastTitles(flashedToasts(t, res)); titles != "Saved,Synced" {
		t.Errorf("the page after the redirect shows %q, want Saved,Synced", titles)
	}
}

func TestWithToastsAppendsToTheHeaderInPrintableASCII(t *testing.T) {
	client := newClient(t, toastRoutes(func(*web.Request) []*notifications.Toast {
		return []*notifications.Toast{notifications.Success("Copied “Ünïcode” 🎉")}
	}))

	res := client.Post("/header", nil).AssertOK()
	header := res.Header.Get(notifications.HeaderToasts)
	for _, c := range header {
		if c < ' ' || c > '~' {
			t.Fatalf("the header holds %q, want printable ASCII", header)
		}
	}
	if !strings.Contains(header, `\ud83c\udf89`) {
		t.Errorf("the header %s doesn't escape the emoji as a surrogate pair", header)
	}
	toasts := notifications.ToastsInHeader(res.Header)
	if titles := toastTitles(anySlice(toasts)); titles != "Earlier,Copied “Ünïcode” 🎉" {
		t.Errorf("the header holds %q, want the earlier toast, then the new one", titles)
	}

	malformed := http.Header{}
	malformed.Set(notifications.HeaderToasts, "{not json")
	if toasts := notifications.ToastsInHeader(malformed); len(toasts) != 0 {
		t.Errorf("a malformed header gives %v, want no toasts", toasts)
	}
}

func TestToastDefaultsAndTranslationsApplyToEveryToast(t *testing.T) {
	client := newClient(t, toastRoutes(func(*web.Request) []*notifications.Toast {
		return []*notifications.Toast{
			notifications.Success("saved", map[string]any{"name": "invoice"}).
				Action(notifications.NewAction("undo").Post("/undo")),
			notifications.Error("failed").Position(notifications.BottomLeft),
		}
	}), func(cfg *notifications.Config) {
		cfg.ToastDefaults = func(toast *notifications.Toast) {
			toast.Position(notifications.TopRight).Duration(3 * time.Second).Action(notifications.NewAction("help").URL("/help"))
		}
		cfg.Translate = func(ctx context.Context, key string) string {
			if translated, ok := map[string]string{"saved": ":Name saved", "undo": "Undo", "help": "Help"}[key]; ok {
				return translated
			}

			return key
		}
	})
	toasts := fakeToasts(t, client)

	toasts.AssertNothingFlashed()
	inertiaClient(client).Post("/flash", nil).AssertOK()

	toasts.AssertFlashed("Invoice saved")
	toasts.AssertNotFlashed("saved")
	flashed := toasts.Flashed()
	if len(flashed) != 2 {
		t.Fatalf("flashed %v, want two toasts", flashed)
	}
	if flashed[0]["position"] != "top-right" || flashed[0]["duration"] != float64(3000) {
		t.Errorf("the first toast is %v, want the defaults' position and duration", flashed[0])
	}
	if labels := actionLabels(flashed[0]); labels != "Help,Undo" {
		t.Errorf("the first toast's actions are %q, want the default's, then its own", labels)
	}
	if flashed[1]["position"] != "bottom-left" || flashed[1]["title"] != "failed" {
		t.Errorf("the second toast is %v, want its own position", flashed[1])
	}
}

func fakeToasts(t *testing.T, client *laraveltest.Client) *notificationstest.Toasts {
	return notificationstest.FakeToasts(t, client)
}

func toastTitles(toasts []any) string {
	titles := make([]string, 0, len(toasts))
	for _, toast := range toasts {
		title, _ := toast.(map[string]any)["title"].(string)
		titles = append(titles, title)
	}

	return strings.Join(titles, ",")
}

func actionLabels(toast map[string]any) string {
	var labels []string
	switch actions := toast["actions"].(type) {
	case []any:
		for _, action := range actions {
			labels = append(labels, action.(map[string]any)["label"].(string))
		}
	}

	return strings.Join(labels, ",")
}

func anySlice(toasts []map[string]any) []any {
	list := make([]any, 0, len(toasts))
	for _, toast := range toasts {
		list = append(list, toast)
	}

	return list
}
