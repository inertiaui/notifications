---
title: Web Push
description: Show notifications on your users' devices while your application is closed, with web push in Chrome, Edge, Firefox, and Safari, without extra packages.
---

# Web Push

Send a notification to a user’s phone or desktop, even after they close your application. Mark an inbox message for push delivery and let users choose which devices receive it in their [notification preferences](/preferences/component#push-notifications-on-this-device). The server encrypts the message for each subscribed device and signs the request to its push service.

An open tab can also show [desktop notifications](/notification-center/browser-alerts#desktop-notifications). The browser alert and the push share a tag so browsers that support replacement show a single notification.

## Quick Start

1. Generate a VAPID key pair to identify your application to browser push services. Supply a contact address on a domain you own.

    ::: code-group

    ```shell [Laravel PHP]
    php artisan inertia-notifications:vapid --subject=mailto:you@your-app.com
    ```

    ```shell [Laravel Rust]
    cargo run -- inertia-notifications:vapid --subject=mailto:you@your-app.com
    ```

    ```shell [Laravel Go]
    laravel inertia-notifications:vapid --subject=mailto:you@your-app.com
    ```

    :::

    Artisan writes the credentials to `.env` and prompts for the contact address if needed. The Laravel Rust and Laravel Go commands print the environment assignments to store with your application's secrets.

2. Enable push and configure the URL users should open from a notification.

    ::: code-group

    ```php [Laravel PHP]
    // config/inertia-notifications.php
    // Publish it with php artisan vendor:publish --tag=inertia-notifications-config if needed.

    return [
        'push' => [
            'enabled' => true,
            // ...
        ],
    ];
    ```

    ```rust [Laravel Rust]
    # let device_cookie_key = [0u8; 32];
    use inertiaui_notifications::{NotificationCenter, Notifications, push::PushConfig};
    use std::env;

    let push = PushConfig::new(
        &env::var("VAPID_PUBLIC_KEY")?, &env::var("VAPID_PRIVATE_KEY")?,
        &env::var("VAPID_SUBJECT")?,
    )?;
    // Load a stable, secret 32-byte device-cookie signing key from application configuration.
    let mut center = NotificationCenter::new().with_push(push, &device_cookie_key)?;
    center.config.origin = env::var("APP_URL")?.parse()?;
    let provider = Notifications::<User>::new(center);
    ```

    ```go [Laravel Go]
    package bootstrap

    import (
    	notifications "github.com/inertiaui/notifications/go"
    	laravel "go.laravel.com"

    	"app/models"
    )

    func Options() laravel.Options {
    	return laravel.Options{
    		Packages: []laravel.Package{
    			notifications.New[models.User](func(cfg *notifications.Config) {
    				cfg.Push.Enabled = true
    			}),
    		},

    		// ...
    	}
    }
    ```

    :::

    On Laravel Go, the package reads the keys and the subject from `VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY`, and `VAPID_SUBJECT`, and every push links to your `APP_URL`.

3. Register the provider and create the device tables. Publish and run the package migrations in Laravel PHP. In Laravel Rust, register the prepared provider and run `cargo run -- migrate`, which runs the package migrations with yours. On Laravel Go, `laravel migrate` runs them with yours too.

    ::: code-group

    ```shell [Laravel PHP]
    php artisan vendor:publish --tag=inertia-notifications-migrations
    php artisan migrate
    ```

    ```rust [Laravel Rust]
    # let provider = inertiaui_notifications::Notifications::<User>::default();
    # builder
    // Register the prepared provider on the application builder.
    .with_providers(move |providers| {
        providers.add(provider);
    })
    ```

    ```shell [Laravel Go]
    laravel migrate
    ```

    :::

    For UUID and ULID recipients, choose the matching column type in the PHP migration. The Rust provider and the Laravel Go package store recipient IDs as strings. See [Run the Migration](/notification-center/setup#run-the-migration).

4. Mark the inbox message for push delivery. Send `InvoicePaid` through the [inbox notification channel](/notification-center/sending-notifications).

    ::: code-group

    ```php [Laravel PHP]
    use App\Models\Invoice;
    use Illuminate\Notifications\Notification;
    use InertiaUI\Notifications\InboxMessage;

    class InvoicePaid extends Notification
    {
        public function __construct(public Invoice $invoice) {}

        public function via(object $notifiable): array
        {
            return ['inbox'];
        }

        public function toInbox(object $notifiable): InboxMessage
        {
            return InboxMessage::make('Invoice :number paid', ['number' => $this->invoice->number])
                ->url(route('invoices.show', $this->invoice))
                ->category('billing')
                ->push();
        }
    }
    ```

    ```rust [Laravel Rust]
    use inertiaui_notifications::{Inbox, InboxDelivery, InboxMessage};

    struct InvoicePaid {
        invoice_id: i64,
        number: String,
    }

    #[laravel::notification]
    impl InvoicePaid {
        #[via(Inbox)]
        fn inbox(&self, _: &User) -> InboxDelivery {
            InboxDelivery::new(
                "InvoicePaid",
                InboxMessage::new(format!("Invoice {} paid", self.number))
                    .url(format!("/invoices/{}", self.invoice_id))
                    .category("billing")
                    .push(),
            )
        }
    }
    ```

    ```go [Laravel Go]
    package notifications

    import (
    	"context"
    	"fmt"

    	notifications "github.com/inertiaui/notifications/go"
    	"go.laravel.com/notification"

    	"app/models"
    )

    type InvoicePaid struct {
    	Invoice models.Invoice
    }

    func (n InvoicePaid) Messages(ctx context.Context, user *models.User) (notification.Messages, error) {
    	return notification.Messages{
    		Channels: []any{notifications.Message{
    			Title:    "Invoice :number paid",
    			Replace:  map[string]any{"number": n.Invoice.Number},
    			URL:      fmt.Sprintf("/invoices/%d", n.Invoice.ID),
    			Category: "billing",
    			Push:     true,
    		}},
    	}, nil
    }
    ```

    :::

5. Check the credentials and device storage before subscribing a browser.

    ::: code-group

    ```shell [Laravel PHP]
    php artisan inertia-notifications:check-push
    ```

    ```shell [Laravel Rust]
    cargo run -- inertia-notifications:check-push
    ```

    ```shell [Laravel Go]
    laravel inertia-notifications:check-push
    ```

    :::

6. Sign in to your application, open the notification preferences, and turn on push for your device, as described in [Turning Push On](#turning-push-on).

7. Send a test push to every subscribed device of user `1`. Inspect the result for each device and see [Troubleshooting](#troubleshooting) if the push service refuses a request.

    ::: code-group

    ```shell [Laravel PHP]
    php artisan inertia-notifications:test-push 1
    ```

    ```shell [Laravel Rust]
    # Use the recipient’s model morph name. The default for User is user.
    cargo run -- inertia-notifications:test-push user 1
    ```

    ```shell [Laravel Go]
    laravel inertia-notifications:test-push 1
    ```

    :::

8. Send the queued pushes. Run a queue worker in Laravel PHP. In Laravel Rust, schedule the `send-pushes` command, which sends up to 100 due pushes per run. On Laravel Go, the package schedules the same command every minute, so run the scheduler.

    ::: code-group

    ```shell [Laravel PHP]
    # Run a worker for the queue connection configured for push.
    php artisan queue:work
    ```

    ```rust [Laravel Rust]
    # builder
    // On the application builder:
    .with_schedule(|schedule, _| {
        schedule.command("inertia-notifications:send-pushes").every_minute();
    })
    ```

    ```shell [Laravel Go]
    # On your server, run schedule:run from cron every minute instead.
    laravel schedule:work
    ```

    :::

## Turning Push On

Users turn push on in the [`NotificationPreferences` component](/preferences/component#push-notifications-on-this-device). While push is enabled, the component shows a **Push** column with a switch for each category, and a **Push notifications on this device** control below the table. The switches choose which categories send a push, on every device of the user. The control turns push on for the device the user is on: its **Turn on for this device** button asks the browser for permission, registers the package's service worker, and saves the device's subscription. There is nothing to copy to your `public` directory, and the public key reaches the browser in the shared prop, so you need no `VITE_` variable.

The control always tells the user why push is off, such as on a site that is not served over HTTPS or from `localhost`, and hides in a browser without web push. [Push Notifications on This Device](/preferences/component#push-notifications-on-this-device) lists each state of the control, and you may build your own control with [`usePush`](/preferences/custom-forms#push-notifications).

### Keeping Devices in Step

Each page checks the device once the user allowed notifications, so push keeps working without the user noticing:

- The page removes a subscription made with an older VAPID key, such as before you [rotated your keys](#rotating-the-keys). A device that the server knows then subscribes again with the new key, without asking the user.
- A device that the server knows, but whose browser lost its subscription, subscribes again without asking.
- A device that the server knows saves its subscription once per page load, so a subscription that the browser replaced reaches the server.
- A page that loaded before the user [removed its device](/preferences/component#other-devices), such as from another device, does not bring the device back. It shows push as off instead.
- A device that the server does not know never subscribes on its own. On a shared computer, the next user does not receive the previous user's pushes, and turns push on with the button instead.

Turning push off removes the subscription from the server first, then from the browser, so a request that fails leaves the device on, with a **Try again** button.

Users can remove a lost phone or laptop from the list of [other devices](/preferences/component#other-devices). To manage the same subscriptions on the server, use the device ID within the signed-in recipient’s account.

| Operation | Laravel PHP | Laravel Rust | Laravel Go |
| --- | --- | --- | --- |
| List devices | `$user->pushDevices` | `push.devices(&recipient.owner(), current_hash).await?` | `notifications.PushDevicesOf(r, &user)` |
| Remove a device | `Push::removeDevice($user, $deviceId)` | `push.remove_device(&recipient.owner(), device_id).await?` | `notifications.RemovePushDevice(r, &user, deviceID)` |

### Opening a Push

Clicking a push focuses an open tab of your application and visits the notification's page with Inertia. Without an open tab, the browser opens one. A push arrives without a sound while the user looks at a tab of your application. The push of a notification closes on the device once the page shows its toast, or once the user reads, archives, or deletes the notification.

### Shared Computers

Forget the previous account’s subscription when a user logs out or another user signs in on the same browser. Laravel PHP handles this through its login and logout events. In Laravel Rust, extract `PushDevice` in the handlers that change the session, then return the normal redirect or response through `after_login` or `after_logout`. On Laravel Go, the package's middleware in the `web` group handles it, so your login and logout handlers need no changes. A failed sign-in leaves the device with its current account.

::: code-group

```php [Laravel PHP]
use Illuminate\Support\Facades\Auth;

// The package's Login listener checks the current browser's subscription.
Auth::login($user);

// In the logout action, the Logout listener forgets that subscription.
Auth::logout();
```

```rust [Laravel Rust]
use inertiaui_notifications::PushDevice;
use laravel::auth::Auth;
use laravel::http::{Redirect, Response};
use laravel::validation::Valid;

async fn login(
    auth: Auth<User>,
    device: PushDevice,
    Valid(form): Valid<Credentials>,
) -> laravel::Result<Response> {
    let user = auth.attempt(&form.email, &form.password).await?;
    device.after_login(&user, Redirect::to("/")).await
}

async fn logout(auth: Auth<User>, device: PushDevice) -> laravel::Result<Response> {
    auth.logout().await?;
    device.after_logout(Redirect::to("/login")).await
}
```

```go [Laravel Go]
# import (
# 	"go.laravel.com/auth"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, user models.User) error {
// The package's middleware checks the current browser's subscription after the request.
if err := auth.Login(r, &user, false); err != nil {
	return err
}

// In the logout handler, the middleware forgets that subscription.
if err := auth.Logout(r); err != nil {
	return err
}
# 	return nil
# }
```

:::

## How It Works

Once a user turns push on for a device, the browser registers the package's service worker, subscribes to its push service with your VAPID public key, and posts the subscription to the package's routes. The server associates the subscription with the signed-in recipient. A device cookie identifies the current browser on later requests.

The `inbox` channel then stores the notification in the notification center and, since its message calls `push`, dispatches a job that sends the push to every device of the user. A user without devices still gets the stored notification, and no job. The package encrypts each push for its device, so the push service cannot read it, and signs it with your VAPID private key.

Only the `inbox` channel pushes, so a push needs the notification center. A user who turned the notification center off for the notification's [category](/preferences/categories), or for every category, gets no push for it, even with its **Push** switch on. The [`NotificationPreferences` component](/preferences/component) greys out a category's **Push** switch while its **In the app** switch is off.

Clicking a push opens the `/_inertia-notifications/{id}/open` route, which marks the notification as read and redirects to its URL. A notification without a URL, or with a URL that would run script, such as `javascript:`, redirects to `/`. The route finds the user's notification in every [team or tenant](/notification-center/teams-and-tenants), so a push of one team opens while another team is current.

The package removes a device once its push service says that it no longer exists, and once the browser's subscription expires. It only accepts the subscriptions of the push services in the [`hosts` option](#configuration), and only sends to them, so a browser cannot make your server send requests to other hosts. A device whose push service you remove from the option keeps its subscription, and receives pushes again once you add the host back.

## Sending Pushes

Call `push` on the inbox message to notify each subscribed device. On Laravel Go, set the message's `Push` field. You can delay the push to give the recipient time to read the notification in the application.

### What a Push Shows

A push shows the title and body of the inbox message. Set the recipient’s locale and translations when sending localized content. On Laravel Go, the `cfg.Translate` function translates the push with the context that sends the notification. Its icon is the avatar of the message's actor when that is an absolute URL, or else the [`icon` option](#configuration). The package shortens a long body first, and then the title, so the push fits in the 4 KB that every push service accepts:

::: code-group

```php [Laravel PHP]
// In the toInbox() method of an InvoicePaid notification
return InboxMessage::make('Invoice :number paid', ['number' => $this->invoice->number])
    ->body('Paid by card.')
    ->url(route('invoices.show', $this->invoice))
    ->actor($this->invoice->customer)
    ->category('billing')
    ->push();
```

```rust [Laravel Rust]
# let invoice = Invoice::default();
use inertiaui_notifications::{InboxMessage, inbox::Actor};

let message = InboxMessage::new("Invoice :number paid")
    .title_param("number", invoice.number.clone())
    .body("Paid by card.")
    .url(format!("/invoices/{}", invoice.id))
    .actor(Actor {
        key: Some(invoice.customer.id.to_string()),
        name: Some(invoice.customer.name.clone()),
        avatar: Some(invoice.customer.avatar_url.clone()),
    })
    .category("billing")
    .push();
center.notify(&recipient, "InvoicePaid", &message).await?;
```

```go [Laravel Go]
# import (
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# func _(invoice models.Invoice, customer models.User) {
// In the Messages method of an InvoicePaid notification
message := notifications.Message{
	Title:   "Invoice :number paid",
	Replace: map[string]any{"number": invoice.Number},
	Body:    "Paid by card.",
	URL:     fmt.Sprintf("/invoices/%d", invoice.ID),
	Actor: &notifications.Actor{
		Key:    fmt.Sprint(customer.ID),
		Name:   customer.Name,
		Avatar: customer.AvatarURL,
	},
	Category: "billing",
	Push:     true,
}
# 	_ = message
# }
```

:::

Each push has the tag of its notification. A notification that [collapses](/notification-center/sending-notifications#collapsing-notifications) into an earlier one has the same tag, so the device replaces the push it showed before. An open page closes the push of a notification that it already showed as a toast. Safari may show a push without running the service worker, so it may keep such a push until the user reads the notification.

The push uses the [Declarative Web Push](https://webkit.org/blog/16535/meet-declarative-web-push/) format, which Safari shows without the service worker on iOS and iPadOS 18.4 and later. Other browsers hand it to the service worker, which shows the same notification.

### Waiting for a Read

You may push a notification only to users who have not read it within a few minutes, such as in an open tab of your application. Include `push` in the channels that [wait for a read](/notification-center/sending-notifications#waiting-for-a-read).

::: code-group

```php [Laravel PHP]
// In the toInbox() method of an InvoicePaid notification
return InboxMessage::make('Invoice :number paid', ['number' => $this->invoice->number])
    ->push()
    ->unlessReadWithin(minutes: 10, channels: ['push']);
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let invoice = Invoice::default();
let message = InboxMessage::new(format!("Invoice {} paid", invoice.number))
    .push()
    .unless_read_within(10, vec!["push".into()])?;
center.notify(&recipient, "InvoicePaid", &message).await?;
```

```go [Laravel Go]
# import (
# 	"time"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# func _(invoice models.Invoice) {
// In the Messages method of an InvoicePaid notification
message := notifications.Message{
	Title:            "Invoice :number paid",
	Replace:          map[string]any{"number": invoice.Number},
	Push:             true,
	UnlessReadWithin: 10 * time.Minute,
	WaitingChannels:  []string{"push"},
}
# 	_ = message
# }
```

:::

The package stores the notification right away, and sends the push ten minutes later. On Laravel PHP, the job that sends the push waits that long. On Laravel Rust and Laravel Go, the push waits in the `inertiaui_push_jobs` table for the first run of the `send-pushes` command after those ten minutes. The package drops the push once the user read, archived, or deleted the notification in the meantime. The inbox item is available throughout the waiting period. A PHP notification can use this delay independently of `ShouldQueue` or the `InteractsWithInbox` trait.

> [!WARNING] The sync connection
> The PHP `sync` queue connection ignores delays, so it sends a waiting push right away. Set the [`connection` option](#configuration) to a queue that a worker runs.

### Notification Hours, Pausing, and Throttling

A push shows exactly when the [browser alerts](/notification-center/browser-alerts) of an open tab would show for the same notification. The package drops the push of a notification that arrives outside the user's [notification hours](/preferences/notification-hours), while the user [paused their notifications](/preferences/pausing), or over the [throttle of its category](/notification-center/real-time-updates#throttling-a-category). It also drops the push of a notification that the user already read or archived, such as on another device.

The notification center still stores these notifications. The package does not hold their pushes for a digest, so a user who comes back from a pause finds the notifications in the panel instead of a burst of pushes.

## Browsers and Environments

Web push needs a browser that supports it, a site on HTTPS or `localhost`, and the VAPID keys that each device subscribed with.

### Browser Support

| Browser | Support |
| --- | --- |
| Chrome and Edge | On desktop and Android. On desktop, the browser should be running, also in the background. |
| Firefox | On desktop and Android. |
| Safari on macOS | Safari 16.1 and later, on macOS 13 and later, also while Safari is not running. |
| Safari on iPhone and iPad | iOS and iPadOS 16.4 and later, only for a site that the user added to the Home Screen. Your site needs a [web app manifest](https://developer.mozilla.org/docs/Web/Manifest) with `"display": "standalone"`. |
| Brave | Only with its "Use Google services for push messaging" setting turned on. |

### Local Development

Browsers offer push on HTTPS sites and on loopback origins such as `http://localhost:8000`. A site on another local domain, such as `http://acme.test`, needs HTTPS, such as with `herd secure` or `valet secure`. The `APP_URL` of your `.env` file should be the same URL, since every push links to it.

Your machine sends each push to the push service of the device, so it needs to reach the internet. Apple refuses pushes whose subject is on `localhost` or `example.com`, so use an address on a domain you own, also locally.

### Rotating the Keys

To rotate the VAPID credentials, generate a fresh pair and install it in every process that sends pushes.

::: code-group

```shell [Laravel PHP]
php artisan inertia-notifications:vapid --force
```

```shell [Laravel Rust]
cargo run -- inertia-notifications:vapid --subject=mailto:you@your-app.com
```

```shell [Laravel Go]
laravel inertia-notifications:vapid --subject=mailto:you@your-app.com
```

:::

Reload the application and worker with the same credentials. Artisan replaces the existing entries when you pass `--force`. The Laravel Rust and Laravel Go commands print the assignments for your secret configuration.

The package skips the devices of the previous keys. Each of them gets pushes again once its user opens your application on it, as the page then subscribes the device with the new keys. The `check-push` command counts the devices that still wait for this.

Use the same keys in every environment that sends to the same devices, such as each of your servers.

## Configuration

Configure the public identity, delivery lifetime, host allowlist, and fallback icon when you enable push.

| Setting | Laravel PHP | Laravel Rust | Laravel Go |
| --- | --- | --- | --- |
| Enable delivery | Set `push.enabled` to `true`. | Pass `PushConfig` and the device-cookie secret to `center.with_push(...)`. | Set `cfg.Push.Enabled` to `true`. The `web` group encrypts the device cookie with your `APP_KEY`. |
| VAPID identity | Set `public_key`, `private_key`, and `subject` in the `push` config. The defaults read `VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY`, and `VAPID_SUBJECT`. | `PushConfig::new(public_key, private_key, subject)` validates the pair and subject. | `cfg.Push.PublicKey`, `PrivateKey`, and `Subject` default to `VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY`, and `VAPID_SUBJECT`. The package validates the pair and subject. |
| Time to live | `push.ttl` defaults to 86,400 seconds. | `PushConfig.ttl` has the same one-day default. | `cfg.Push.TTL` has the same one-day default. |
| Push services | `push.hosts` lists the allowed services. | `PushConfig.hosts` lists the allowed services. | `cfg.Push.Hosts` lists the allowed services. |
| Fallback icon | `push.icon` accepts an absolute URL. | Set `PushConfig.icon` to an absolute URL. | Set `cfg.Push.Icon` to an absolute URL. |
| Subscription storage | `push.table` defaults to `push_subscriptions`. Choose the name before migrating. | The package migrations create `inertiaui_push_devices` on the application's default connection, or on the one that `CenterConfig.connection` names. | The package migrations create `inertiaui_push_devices` on the application's default connection, or on the one that `cfg.Connection` names. |
| Worker | `push.connection` and `push.queue` default to the application’s queue connection and queue. | Schedule the `inertia-notifications:send-pushes` command every minute. | The package schedules the `inertia-notifications:send-pushes` command every minute. |

The `hosts` option lists the push services of Chrome, Firefox, Safari, and Edge: `fcm.googleapis.com`, `*.push.services.mozilla.com`, `*.push.apple.com`, and `*.notify.windows.com`.

While push is enabled and no channel of the [preferences](/preferences/categories) covers `push`, the package adds a `push` channel labeled **Push**. You may list your own channel instead, such as to change its label:

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'preferences' => [
        'channels' => [
            'inbox' => ['label' => 'In the app', 'via' => ['inbox', 'database', 'broadcast']],
            'mail' => ['label' => 'Email', 'via' => ['mail']],
            'push' => ['label' => 'On your devices', 'via' => ['push']],
        ],
    ],
];
```

```rust [Laravel Rust]
use inertiaui_notifications::preferences::Channel;

// Configure the center before registering its provider.
center.config.preferences.channels.insert(
    "push".into(),
    Channel::new("On your devices", &["push"]),
);
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.Channels = append(cfg.Preferences.Channels, notifications.PreferenceChannel{
	Key:   "push",
	Label: "On your devices",
	Via:   []string{"push"},
})
# }
```

:::

A category that lists its own `channels` without that channel has no **Push** switch, and its pushes always send, like those of any channel that a category does not offer.

> [!WARNING] Missing keys
> Configure both keys and a contact address before enabling push. Invalid credentials stop the PHP shared prop from loading on signed-in pages and cause `PushConfig::new` to return an error in Rust. On Laravel Go, the application doesn't start, since the package's `Register` returns the error.

## Testing

Give the recipient a test device, trigger a notification, and assert that the device received it. A fake or injected transport lets the test run locally.

::: code-group

```php [Laravel PHP]
use App\Models\Invoice;

it('pushes the paid invoice to the customer', function () {
    $this->fakePush();

    $invoice = Invoice::factory()->create(['number' => 'INV-7']);

    $this->createPushSubscription($invoice->user);

    $this->post(route('invoices.pay', $invoice))->assertRedirect();

    $this->assertPushed($invoice->user, 'Invoice INV-7 paid');
    $this->assertPushed($invoice->user, fn (array $push) => str_ends_with($push['navigate'], '/open'));
    $this->assertNotPushed($invoice->user, 'Payment failed');
});
```

```rust [Laravel Rust]
use inertiaui_notifications::{InboxMessage, Recipient, push::*};
use std::sync::Arc;

struct AcceptPush;
impl PushTransport for AcceptPush {
    fn post(&self, request: PushRequest) -> PushFuture<'_> {
        Box::pin(async move {
            assert_eq!(request.endpoint.host_str(), Some("fcm.googleapis.com"));
            assert!(!request.body.is_empty());
            Ok(PushResponse { status: 201, reason: None })
        })
    }
}

// Inject a transport into the center of a test that refreshes the database.
let (public, private) = Vapid::generate_keys()?;
let config = PushConfig::new(&public, &private, "mailto:push@acme.test")?;
let push = PushService::with_transport(config, Arc::new(AcceptPush));
center.push = Some(push.clone());
center.config.preferences.push_enabled = true;

let recipient = Recipient::new("user", 1);
// Public browser key material from the RFC 8291 example.
let subscription = serde_json::from_value(serde_json::json!({
    "endpoint": "https://fcm.googleapis.com/test",
    "keys": {
        "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        "auth": "BTBZMqHH6r4Tts7J_aSIgg"
    }
}))?;
push.subscribe(&recipient.owner(), None, subscription, None).await?;
let message = InboxMessage::new("Invoice INV-7 paid").push();
let item = center.notify(&recipient, "InvoicePaid", &message).await?.unwrap();
assert_eq!(item["title"], "Invoice INV-7 paid");
let results = push.deliver_due(&center.inbox, 1).await?;
assert_eq!(results.len(), 1);
assert!(results[0].delivered());
```

```go [Laravel Go]
package feature_test

import (
	"fmt"
	"strings"
	"testing"

	"github.com/inertiaui/notifications/go/notificationstest"
	"go.laravel.com/model"

	"app/database/factories"
	"app/models"
	"app/tests"
)

func TestThePaidInvoiceIsPushedToTheCustomer(t *testing.T) {
	client := tests.New(t)
	pushes := notificationstest.FakePush(t, client)

	customer := client.Create(factories.User)
	notificationstest.CreatePushDevice(t, client.Context(), &customer)

	invoice := models.Invoice{UserID: customer.ID, Number: "INV-7"}
	if err := model.Create(client.Context(), &invoice); err != nil {
		t.Fatal(err)
	}

	client.Post(fmt.Sprintf("/invoices/%d/pay", invoice.ID), nil).AssertRedirectBack()

	pushes.AssertPushed(&customer, "Invoice INV-7 paid")
	pushes.AssertNotPushed(&customer, "Payment failed")

	pushed := pushes.Pushed(&customer)
	if len(pushed) != 1 || !strings.HasSuffix(pushed[0]["navigate"].(string), "/open") {
		t.Errorf("got %v, want one push that opens the notification", pushed)
	}
}
```

:::

Use `PushTransport` to inspect the encrypted request, the returned inbox item to assert on the title and body, and `deliver_due` to check whether the device accepted it. Delayed jobs become eligible for delivery at their scheduled time.

In PHP, `InteractsWithNotificationCenter::fakePush()` supplies test VAPID credentials when needed. Its recorder exposes the plaintext notification, the subscription ID and the whole payload through `recordedPushes()`.

On Laravel Go, `notificationstest.FakePush` records the pushes of the application that the test client drives instead of sending them, and `notificationstest.CreatePushDevice` gives a user a device. It needs `cfg.Push.Enabled`, and the package generates VAPID keys in the testing environment when none are configured. `Pushed` returns the notification of each push, with fields such as `title`, `body`, `navigate`, `tag`, `icon`, and `device`. To inspect the encrypted requests instead, set `cfg.Push.Transport` to your own `notifications.PushTransport`.

| PHP assertion | Passes when |
| --- | --- |
| `assertPushed($notifiable, $callback)` | A matching push reached one of the model’s devices. The callback receives fields such as `title`, `body`, `navigate`, `tag`, `icon`, and `subscription`. |
| `assertNotPushed($notifiable, $callback)` | No matching push reached any of the model’s devices. |
| `assertNothingPushed()` | No push reached any device. |

The `Pushes` that `FakePush` returns on Laravel Go has the same assertions as methods, such as `pushes.AssertNothingPushed()`. They take a title in place of a callback.

The PHP fake runs jobs on the `sync` connection, which sends delayed pushes immediately. With `Queue::fake()`, the job stays in the fake queue until your test runs it. While the Laravel Go fake records, a push goes out as soon as its notification is stored, also one that waits for a read.

## Troubleshooting

Start with the configuration check and a test push to one recipient, as shown in [Quick Start](#quick-start). Check which devices accepted the request and compare any refusal with the symptoms below.

Every backend sends each push once. A device whose push service refuses the push, or can't be reached, doesn't receive it later. The notification stays in the user's notification center either way.

| Symptom | Cause | Fix |
| --- | --- | --- |
| Push setup reports missing VAPID keys. | Push is enabled before supplying its credentials. | Generate the keys in [Quick Start](#quick-start), configure the application and worker, and reload both. Refresh Laravel PHP’s config cache if used. |
| VAPID key validation reports a mismatched pair. | The keys come from two pairs, such as from two environments. | Copy both keys from the same pair, or [rotate the keys](#rotating-the-keys). |
| The public key or private scalar is invalid. | A key is not a valid P-256 key, such as one that was cut short or changed when it was copied. | Copy both keys again from the same pair, or [rotate the keys](#rotating-the-keys). |
| The preferences show no **Push** column. | Push is not enabled, or the cached configuration predates it. | Enable push in the application’s [configuration](#configuration) and reload it. |
| The preferences say that push needs a secure connection. | The page is not on HTTPS or `localhost`. | Serve the site over HTTPS, as described in [Local Development](#local-development). |
| An iPhone says that push only works from the Home Screen. | Safari on iOS only offers push to sites on the Home Screen. | Add a web app manifest, add the site to the Home Screen, and open it from there. |
| Turning push on fails in Brave. | Brave turns off Google's push service. | Turn on "Use Google services for push messaging" in Brave's privacy settings. |
| Turning push on answers with "The push service [...] is not in the [inertia-notifications.push.hosts] config". | The browser uses a push service that the `hosts` option does not list. | Add its host to the `hosts` option. |
| `test-push` shows a 403 from `web.push.apple.com`, such as `BadJwtToken`. | Apple refuses the subject. | Set `VAPID_SUBJECT` to an address or URL on a domain you own, not `localhost` or `example.com`. |
| `test-push` shows a 401 or 403 from `fcm.googleapis.com`. | The device subscribed with other keys, such as those of another environment. | Use the same keys everywhere, and open your application on the device again. |
| `test-push` shows another 400, 401, or 403. | The push service refuses the VAPID token. | Run the [configuration check](#quick-start) to check the keys and the subject. |
| `test-push` shows a 404 or 410. | The user blocked notifications or cleared the site data. | Nothing. The package removed the device, and the user may turn push on again. |
| `test-push` shows a 413. | The push is larger than the push service accepts. | Use a shorter `icon` option and `APP_URL`, since the package only shortens the title and body of a push. |
| `test-push` shows a 429. | The push service limits how many pushes it accepts from your server. | Try again later. |
| `test-push` shows "Not sent" with another VAPID public key. | The device subscribed before you rotated the keys. | Open your application on the device, which subscribes it with the new keys. |
| `test-push` shows "Not sent: The subscription expired." | The browser said that its subscription expired, so the package removed the device. | Turn push on again in that browser. |
| `test-push` shows "Not sent: The push service [...] is not in the [inertia-notifications.push.hosts] config." | The device subscribed before its push service left the `hosts` option. | Add the host to the `hosts` option again, or let the user turn push on in a browser whose push service the option lists. |
| `test-push` shows "Not sent" with a connection error, such as `Could not resolve host`. | Your server could not reach the push service. | Allow your server to make outgoing HTTPS requests to the push services of the [`hosts` option](#configuration). |
| Push services accept the test push, but nothing shows. | The operating system silences the browser, such as with Focus or Do Not Disturb. | Allow notifications for the browser in the system settings. |
| Pushes arrive late, or only after a deploy. | No queue worker runs the jobs. | Start the configured queue worker in Laravel PHP, schedule the `inertia-notifications:send-pushes` command in Laravel Rust, or run the scheduler in Laravel Go. |
| No notification is pushed. | The message did not request push or did not reach the inbox. | Send the message through the inbox and call `push` on it, or set its `Push` field in Laravel Go. |
| A notification arrives without a push. | It arrived outside the notification hours, during a pause, over its throttle, or after the user read it. | Nothing. See [Notification Hours, Pausing, and Throttling](#notification-hours-pausing-and-throttling). |
| A category is never pushed to a user. | The user turned the notification center off for the category, or for every category. | Nothing. A push [needs the notification center](#how-it-works). |
