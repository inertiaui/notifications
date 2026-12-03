---
title: Testing the Notification Center
description: Assert on stored inbox notifications, including their translated titles, categories and read state.
---

# Testing the Notification Center

Exercise a delivery, then check what the recipient can read from the inbox. In PHP, add the inbox assertions to the base test case. In Rust, resolve the notification center in a test whose application refreshes the database, as new Laravel Rust applications do. Each test then runs on its own copy of the database, with the notification tables in it.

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

:::

Check the title as it appears to the recipient, along with fields such as the category and read timestamp. PHP assertions also accept a callback that receives the [item fields](/notification-center/custom-markup#custom-item-markup).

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

:::

For more targeted checks, PHP’s `InteractsWithNotificationCenter` trait queries a model’s personal notifications across contexts, including archived and snoozed rows. Rust’s `find_personal` looks up an exact personal ID across contexts. Use `paginate` with a filter to check the list shown to the recipient. The PHP assertion names below are available on the test case.

| Assertion | Passes when |
| --- | --- |
| `assertInboxMessage($notifiable, $callback, $times)` | The model has a matching notification, or exactly `$times` of them. Without a title or callback, any notification matches. |
| `assertInboxMessageMissing($notifiable, $callback)` | The model has no matching notification. |
| `assertNoInboxMessages($notifiable)` | The model has no notifications. |
| `assertMarkedRead($notifiable, $callback)` | At least one notification matches, and each match is read. Without a title or callback, every notification must be read. |
| `assertMarkedUnread($notifiable, $callback)` | At least one notification matches, and each match is unread. Without a title or callback, every notification must be unread. |
| `assertArchived($notifiable, $callback)` | At least one notification matches, and each match is archived. Without a title or callback, every notification must be archived. |

> [!WARNING] Notification fakes
> To verify the stored inbox row, let the inbox channel execute. In PHP, `Notification::fake` prevents that write.

See also the testing guides for [preferences](/preferences/testing), [digests and notification hours](/preferences/testing#digests-and-notification-hours), and [web push](/notification-center/web-push#testing).
