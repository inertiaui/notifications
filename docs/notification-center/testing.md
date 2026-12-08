---
title: Testing the Notification Center
description: Assert on stored inbox notifications, including their translated titles, categories and read state.
---

# Testing the Notification Center

Exercise a delivery, then check what the recipient can read from the inbox. In PHP, add the inbox assertions to the base test case. In Rust, resolve the notification center in a test whose application refreshes the database, as new Laravel Rust applications do. On Laravel Go, call the `notificationstest` functions in a test built by `tests.New`, which new Laravel Go applications define in `tests/tests.go` with `laraveltest.RefreshDatabase`. The package's migrations run with yours. Each test then runs on its own copy of the database, with the notification tables in it.

::: code-group

```php [Laravel PHP]
namespace Tests;

use Illuminate\Foundation\Testing\TestCase as BaseTestCase;
use InertiaUI\Notifications\Testing\InteractsWithNotificationCenter;

abstract class TestCase extends BaseTestCase
{
    use InteractsWithNotificationCenter;
}
```

```rust [Laravel Rust]
// src/testing.rs
use laravel::foundation::ApplicationBuilder;

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .refresh_database()
}
```

```go [Laravel Go]
package tests

import (
	"testing"

	"go.laravel.com/laraveltest"

	"app/bootstrap"
)

func New(t testing.TB, with ...laraveltest.Option) *laraveltest.Client {
	with = append([]laraveltest.Option{
		// ...
		laraveltest.RefreshDatabase,
	}, with...)

	return laraveltest.New(t, bootstrap.Options(), with...)
}
```

:::

Check the title as it appears to the recipient, along with fields such as the category and read timestamp. PHP assertions also accept a callback that receives the [item fields](/notification-center/custom-markup#custom-item-markup). On Laravel Go, `notificationstest.Messages` returns the same fields for your own checks.

::: code-group

```php [Laravel PHP]
use App\Models\Invoice;

it('tells the customer that the invoice was paid', function () {
    $invoice = Invoice::factory()->create(['number' => 'INV-7']);

    $this->post(route('invoices.pay', $invoice))->assertRedirect();

    $this->assertInboxMessage($invoice->user, 'Invoice INV-7 paid');
    $this->assertInboxMessage($invoice->user, fn (array $message) => $message['category'] === 'billing', times: 1);
    $this->assertInboxMessageMissing($invoice->user, 'Payment failed');
    $this->assertMarkedUnread($invoice->user, 'Invoice INV-7 paid');
});
```

```rust [Laravel Rust]
# use inertiaui_notifications::{NotificationCenter, Recipient};
#[laravel::test]
async fn the_customer_receives_an_unread_invoice() -> laravel::Result<()> {
    let center = laravel::resolve::<NotificationCenter>().await?;
    let recipient = Recipient::new("user", 1);
    let id = uuid::Uuid::new_v4().to_string();
    let message = inertiaui_notifications::InboxMessage::new("Invoice INV-7 paid").category("billing");

    center.deliver(&recipient, &id, "invoice-paid", &message).await?;
    let scope = center.scope(&recipient).await?;
    let item = center.inbox.find(&scope, &id).await?.expect("stored invoice");
    assert_eq!(item["title"], "Invoice INV-7 paid");
    assert_eq!(item["category"], "billing");
    assert!(item["readAt"].is_null());
    assert_eq!(center.inbox.counts(&scope).await?.unread, 1);
    Ok(())
}
```

```go [Laravel Go]
package feature_test

import (
	"fmt"
	"testing"

	"github.com/inertiaui/notifications/go/notificationstest"
	"go.laravel.com/model"

	"app/database/factories"
	"app/models"
	"app/tests"
)

func TestTheCustomerIsToldThatTheInvoiceWasPaid(t *testing.T) {
	client := tests.New(t)
	customer := client.Create(factories.User)

	invoice := models.Invoice{UserID: customer.ID, Number: "INV-7"}
	if err := model.Create(client.Context(), &invoice); err != nil {
		t.Fatal(err)
	}

	client.Post(fmt.Sprintf("/invoices/%d/pay", invoice.ID), nil).AssertRedirectBack()

	ctx := client.Context()
	notificationstest.AssertInboxMessage(t, ctx, &customer, "Invoice INV-7 paid")
	notificationstest.AssertInboxMessageMissing(t, ctx, &customer, "Payment failed")
	notificationstest.AssertMarkedUnread(t, ctx, &customer, "Invoice INV-7 paid")

	messages := notificationstest.Messages(t, ctx, &customer)
	if len(messages) != 1 || messages[0]["category"] != "billing" {
		t.Errorf("got %v, want one billing notification", messages)
	}
}
```

:::

For more targeted checks, PHP’s `InteractsWithNotificationCenter` trait queries a model’s personal notifications across contexts, including archived and snoozed rows. Rust’s `find_personal` looks up an exact personal ID across contexts. Use `paginate` with a filter to check the list shown to the recipient. On Laravel Go, `notificationstest.Messages` returns every notification of the user in every context, including archived and snoozed ones.

The PHP assertion names below are available on the test case. The `notificationstest` package of Laravel Go has the same assertions as functions, such as `notificationstest.AssertMarkedRead`. They take a title in place of a callback, and `AssertInboxMessage` needs a title and takes no count.

| Assertion | Passes when |
| --- | --- |
| `assertInboxMessage($notifiable, $callback, $times)` | The model has a matching notification, or exactly `$times` of them. Without a title or callback, any notification matches. |
| `assertInboxMessageMissing($notifiable, $callback)` | The model has no matching notification. |
| `assertNoInboxMessages($notifiable)` | The model has no notifications. |
| `assertMarkedRead($notifiable, $callback)` | At least one notification matches, and each match is read. Without a title or callback, every notification must be read. |
| `assertMarkedUnread($notifiable, $callback)` | At least one notification matches, and each match is unread. Without a title or callback, every notification must be unread. |
| `assertArchived($notifiable, $callback)` | At least one notification matches, and each match is archived. Without a title or callback, every notification must be archived. |

> [!WARNING] Notification fakes
> To verify the stored inbox row, let the inbox channel execute. In PHP, `Notification::fake` prevents that write. On Laravel Go, the fake that `notificationtest.New` installs prevents it too.

See also the testing guides for [preferences](/preferences/testing), [digests and notification hours](/preferences/testing#digests-and-notification-hours), and [web push](/notification-center/web-push#testing).
