---
title: Testing Toasts
description: Verify the toasts a request flashes and inspect what reaches a page, redirect, or JSON response.
---

# Testing Toasts

Record the toasts a request flashes to check their titles, types, and order. For an invoice endpoint, send the same request a customer would make. In a Laravel Rust feature test, `builder` is your configured application builder in testing mode. In a Laravel Go feature test, `notificationstest.FakeToasts` records the toasts of the application that the test client drives.

::: code-group

```php [Laravel PHP]
use InertiaUI\Notifications\Toast;
use InertiaUI\Notifications\ToastType;

it('confirms the invoice was sent', function () {
    Toast::fake();

    $this->post('/invoices', ['amount' => 1500])->assertRedirect();

    Toast::assertFlashed('Invoice sent');
    Toast::assertFlashed(fn (Toast $toast) => $toast->getType() === ToastType::Success, times: 1);
    Toast::assertNotFlashed('Payment failed');
});
```

```rust [Laravel Rust]
# let builder = builder.for_testing(env!("CARGO_MANIFEST_DIR"));
use inertiaui_notifications::{ToastConfig, ToastFake};
use laravel::testing::MakesHttpRequests;

let fake = ToastFake::default();
let recording = ToastConfig::default().record_with(fake.clone());
let app = builder.with_config(move |config, _| {
    config.set(recording);
}).create();

app.post("/invoices").json(serde_json::json!({"amount": 1500})).await.assert_redirect();

fake.assert_flashed("Invoice sent");
assert_eq!(fake.flashed().len(), 1);
assert_eq!(fake.flashed()[0]["type"], "success");
fake.assert_not_flashed("Payment failed");
```

```go [Laravel Go]
package feature_test

import (
	"net/url"
	"testing"

	"github.com/inertiaui/notifications/go/notificationstest"

	"app/database/factories"
	"app/tests"
)

func TestTheInvoiceWasSent(t *testing.T) {
	client := tests.New(t)
	user := client.Create(factories.User)
	toasts := notificationstest.FakeToasts(t, client)

	client.ActingAs(&user).
		Post("/invoices", url.Values{"amount": {"1500"}}).
		AssertRedirect("/invoices")

	toasts.AssertFlashed("Invoice sent")

	flashed := toasts.Flashed()
	if len(flashed) != 1 || flashed[0]["type"] != "success" {
		t.Errorf("flashed %v, want one success toast", flashed)
	}

	toasts.AssertNotFlashed("Payment failed")
}
```

:::

For an empty queue, use `Toast::assertNothingFlashed()`, `fake.assert_nothing_flashed()`, or `toasts.AssertNothingFlashed()`. Every recorder leaves the toasts available for assertions on the response.

You may also assert on the toasts that a response delivers, with or without the fake. These are the toasts flashed for the page a redirect leads to, the toasts in an Inertia page, and the toasts in the header of a [JSON response](/toasts/json-endpoints). Toasts that a response leaves in the session for a later page do not count:

::: code-group

```php [Laravel PHP]
$this->post('/invoices', ['amount' => 1500])->assertToast('Invoice sent', ToastType::Success);

$this->get('/welcome')->assertToast(fn (array $toast) => str_starts_with($toast['title'], 'Welcome'));

$this->get('/dashboard')->assertNoToasts();
```

```rust [Laravel Rust]
# use laravel::testing::MakesHttpRequests;
# let page = app.get("/invoices").await;
# let response = app.post("/messages/1/archive").await;
use inertiaui_notifications::toast::ToastHeader;

// Inspect the Inertia page reached after the redirect.
page.assert_inertia()
    .flash("inertiaui.toasts.0.title", "Invoice sent")
    .flash("inertiaui.toasts.0.type", "success");

// For a JSON endpoint, inspect its final response headers.
let toasts = ToastHeader::get(response.headers());
assert!(toasts.is_empty());
```

```go [Laravel Go]
# import (
# 	"net/url"
# 	"testing"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/laraveltest"
#
# 	"app/models"
# )
#
# func _(t *testing.T, client *laraveltest.Client, user models.User) {
// Inspect the Inertia page reached after the redirect.
client.ActingAs(&user).
	Post("/invoices", url.Values{"amount": {"1500"}}).
	AssertFlash("inertiaui.toasts.0.title", "Invoice sent").
	AssertFlash("inertiaui.toasts.0.type", "success")

// For a JSON endpoint, send the header of Inertia's HTTP client and read the response's header.
res := client.ActingAs(&user).
	WithHeader(notifications.HeaderToasts, "").
	PostJSON("/messages/1/archive", nil).
	AssertOK()

toasts := notifications.ToastsInHeader(res.Header)
if len(toasts) != 1 || toasts[0]["title"] != "Message archived" {
	t.Errorf("the response's toasts are %v, want Message archived", toasts)
}
# }
```

:::

On Laravel Go, the test client follows the redirect, so `AssertFlash` checks the page that the redirect leads to. A test request only receives the toasts in its header when it sends the `X-InertiaUI-Toasts` header, as Inertia's HTTP client does.

Assert on the same fields the frontend receives, including `type`, `title`, `description`, `id`, and `actions`.
