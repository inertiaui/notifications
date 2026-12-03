<!-- Generated from docs/toasts/testing.md with `pnpm docs:guide`. Edit the docs instead. -->

# Testing Toasts

Record the toasts a request flashes to check their titles, types, and order. For an invoice endpoint, send the same request a customer would make. In a Laravel Rust feature test, `builder` is your configured application builder in testing mode.

**Laravel PHP**

```php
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

**Laravel Rust**

```rust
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

For an empty queue, use `Toast::assertNothingFlashed()` or `fake.assert_nothing_flashed()`. Both recorders leave the toasts available for assertions on the response.

You may also assert on the toasts that a response delivers, with or without the fake. These are the toasts flashed for the page a redirect leads to, the toasts in an Inertia page, and the toasts in the header of a [JSON response](toasts-json-endpoints.md). Toasts that a response leaves in the session for a later page do not count:

**Laravel PHP**

```php
$this->post('/invoices', ['amount' => 1500])->assertToast('Invoice sent', ToastType::Success);

$this->get('/welcome')->assertToast(fn (array $toast) => str_starts_with($toast['title'], 'Welcome'));

$this->get('/dashboard')->assertNoToasts();
```

**Laravel Rust**

```rust
use inertiaui_notifications_core::toast::ToastHeader;

// Inspect the Inertia page reached after the redirect.
page.assert_inertia()
    .flash("inertiaui.toasts.0.title", "Invoice sent")
    .flash("inertiaui.toasts.0.type", "success");

// For a JSON endpoint, inspect its final response headers.
let toasts = ToastHeader::get(response.headers());
assert!(toasts.is_empty());
```

Assert on the same fields the frontend receives, including `type`, `title`, `description`, `id`, and `actions`.
