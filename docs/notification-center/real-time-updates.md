---
title: Real-Time Updates
description: Show notifications the moment they are sent with Laravel broadcasting and Echo. Run code on arrival, throttle a category, share changes with other sessions, or poll the counts.
---

<script setup>
import DocsExample from '../.vitepress/theme/components/DocsExample.vue'
import LiveInboxDemo from '../.vitepress/theme/components/LiveInboxDemo.vue'
</script>

# Real-Time Updates

By default, the counts update with every Inertia visit. To show a notification the moment it is sent, enable the `broadcast_notifications` option and pass Laravel Echo to `initNotifications`. Without broadcasting, you may [poll the counts](#polling) instead.

## Broadcast Notifications

First, configure your Laravel broadcast connection and Echo. Authorize the private inbox channel for its recipient. [Laravel broadcasting documentation](https://laravel.com/docs/broadcasting)

::: code-group

```bash [Laravel PHP]
php artisan install:broadcasting
```

```rust [Laravel Rust]
# use laravel::model::Model;
use inertiaui_notifications::authorize_inbox;

// In the application's routing configuration.
# builder.with_routing(|routing, _| {
routing.channels(|channels| {
    channels.private(&format!("{}.{{id}}", User::META.morph), authorize_inbox::<User>);
});
# });
```

:::

Use a channel name that matches the authenticated recipient's broadcast channel. On Laravel Go, the package registers the private channel of each user, named after the user model's morph name, such as `user.{id}`.

Then enable the `broadcast_notifications` option:

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'inbox' => [
        // ...
        'broadcast_notifications' => true,
    ],
];
```

```rust [Laravel Rust]
# use inertiaui_notifications::CenterConfig;
// Inside Application::configure().with_config(|config, _| { ... })
config.section_mut::<CenterConfig>().broadcast_notifications = true;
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
				cfg.BroadcastNotifications = true
			}),
		},
		// ...
	}
}
```

:::

When broadcasting is enabled, new deliveries emit `inertiaui.inbox.arrived` on the recipient’s private channel, subject to the [category throttle](#throttling-a-category). In PHP the event class is `InboxNotificationArrived`. A user who disables the inbox for a category receives no arrival for that category.

You can continue to broadcast application events for your own Echo listeners. In PHP, notifications may also keep their own `broadcast` channel and `toBroadcast` method.

Finally, pass Echo to `initNotifications`. You may pass the Echo instance or a function that returns it:

<DocsExample>
    <LiveInboxDemo example="realtime" />
</DocsExample>

::: code-group

```js [Vue]
import { echo } from '@laravel/echo-vue'
import { initNotifications } from '@inertiaui/notifications-vue'

initNotifications({ inbox: { echo } })
```

```js [React]
import { echo } from '@laravel/echo-react'
import { initNotifications } from '@inertiaui/notifications-react'

initNotifications({ inbox: { echo } })
```

```js [laravel-echo]
initNotifications({ inbox: { echo: () => window.Echo } })
```

:::

The notification center listens on the user's channel from the [shared prop](/notification-center/configuration#the-shared-prop), which follows the PHP user model's `receivesBroadcastNotificationsOn` method or the Rust recipient's `channel()`. On Laravel Go, the channel is the user model's morph name and ID, such as `user.1`. It switches channels once another user signs in, and stops listening once the user signs out. Your own listeners on the same channel keep working.

A notification that arrives in real time shows in the following places:

- The bell counts it.
- The panel and the [`NotificationList`](/notification-center/notifications-page) show it at the top, or behind a button while the user has [scrolled down the list](/notification-center/component#new-notifications-while-scrolling).
- A toast shows it when its message calls [`toast`](/notification-center/sending-notifications#showing-a-toast), or for the notifications of the `arrivalToasts` option, unless the panel is open.

Broadcasts sent while the WebSocket connection is down are lost, so the notification center requests the counts again once it reconnects.

> [!INFO] Queued broadcasts
> Arrival events follow the committed inbox write. PHP queues a `ShouldBroadcast` event, and the Rust adapter dispatches through Laravel's broadcast connection in a background task. Laravel Go queues the broadcast on the application's queue, after any open database transaction commits.

## Running Code on Arrival

You may run your own code for each notification that arrives in real time, such as playing a sound, by passing the `onArrival` option. It receives the notification with the [fields of a notification item](/notification-center/custom-markup#custom-item-markup):

::: code-group

```js [Vue]
import { echo } from '@laravel/echo-vue'
import { initNotifications } from '@inertiaui/notifications-vue'

initNotifications({
    inbox: {
        echo,
        onArrival: (item) => item.category === 'deployments' && new Audio('/sounds/ping.mp3').play(),
    },
})
```

```js [React]
import { echo } from '@laravel/echo-react'
import { initNotifications } from '@inertiaui/notifications-react'

initNotifications({
    inbox: {
        echo,
        onArrival: (item) => item.category === 'deployments' && new Audio('/sounds/ping.mp3').play(),
    },
})
```

:::

The callback runs once per notification, after the notification center shows it and before its toast, including notifications that the [unsnooze command](/notification-center/component#snoozing) brings back. To listen from a component, call `inboxStore.onArrival(callback)`, which returns a function that stops listening.

## Throttling a Category

You may limit how many toasts, real-time arrivals, and pushes a user receives for a category, such as one comment notification per minute. List the categories in the `throttle` option of the inbox configuration, each with a `limit` per number of `seconds`. On Laravel Go, a `notifications.Throttle` holds a `Limit` per `Per` duration of at least a second:

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'inbox' => [
        // ...
        'throttle' => [
            'comments' => ['limit' => 1, 'seconds' => 60],
        ],
    ],
];
```

```rust [Laravel Rust]
use inertiaui_notifications::{CenterConfig, Throttle};

config.section_mut::<CenterConfig>().throttle.insert(
    "comments".into(), Throttle { limit: 1, seconds: 60 },
);
```

```go [Laravel Go]
# import (
# 	"time"
#
# 	notifications "github.com/inertiaui/notifications/go"
# )
#
# func _(cfg *notifications.Config) {
cfg.Throttle = map[string]notifications.Throttle{
	"comments": {Limit: 1, Per: time.Minute},
}
# }
```

:::

The limit applies per user. The package still stores a notification over the limit, but the notification shows no toast, does not arrive in real time, and gets no [push](/notification-center/web-push). The bell counts it on the next Inertia visit. Application broadcasts sent separately keep their own delivery rules.

> [!NOTE] Shared throttle state
> Web requests and queued deliveries need to share their throttle state. PHP uses Laravel's rate limiter and its configured cache, such as `database` or `redis`. Laravel Rust and Laravel Go count deliveries in the application's database.

## Changes in Other Sessions

A notification that the user marks as read in one tab shows as read in their other tabs of the same browser right away.

To update the user's other browsers and devices as well, set up broadcasting and Echo as described in [Broadcast Notifications](#broadcast-notifications), and enable the `broadcast_changes` option:

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'inbox' => [
        // ...
        'broadcast_changes' => true,
    ],
];
```

```rust [Laravel Rust]
# use inertiaui_notifications::CenterConfig;
config.section_mut::<CenterConfig>().broadcast_changes = true;
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.BroadcastChanges = true
# }
```

:::

When a user changes a notification, their other sessions receive `inertiaui.inbox.changed` on the private recipient channel. The initiating socket is excluded. Server-side [updates and retractions](/notification-center/reading-and-changing#updating-and-retracting-notifications) reach every session.

To run your own code for each change that arrives, call `inboxStore.onChange(callback)`, which returns a function that stops listening. The callback receives the change, such as `{ kind: 'update', item }` for a notification that the server updated, or `{ kind: 'delete', ids }` for those it retracted.

> [!INFO] Queued broadcasts
> PHP queues the `ShouldBroadcast` event. The Rust adapter invokes Laravel's broadcast connection from a background task after the store commits. Laravel Go queues the broadcast on the application's queue, after any open database transaction commits.

## Polling

Without Echo, you may let the notification center request the counts at an interval instead. Pass the interval in milliseconds as the `poll` option:

```js
initNotifications({ inbox: { poll: 30_000 } })
```

Polling pauses while the tab is hidden, and only updates the counts. The panel loads the new notifications once it opens.

## Options

The `initNotifications` function accepts the following real-time options under the `inbox` key:

| Option | Default | Description |
| --- | --- | --- |
| `echo` | none | Laravel Echo, or a function that returns it. Pass `null` to stop listening. |
| `arrivalToasts` | `'requested'` | Which arrivals show a toast: those that call `toast` (`'requested'`), every unread one (`'all'`), or `'none'`. |
| `poll` | `false` | Milliseconds between requests for the counts. |
| `onArrival` | none | Runs for each notification that arrives in real time. See [Running Code on Arrival](#running-code-on-arrival). |

The `inbox` key also takes the options of the [browser alerts](/notification-center/browser-alerts), which reach users in their other tabs, and the `prop` option of the [shared prop](/notification-center/configuration#the-shared-prop).
