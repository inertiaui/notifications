---
title: Configuring the Notification Center
description: Configure inbox actions, filters, broadcasts, shared counts and retention for your notification center.
---

# Configuring the Notification Center

Choose which actions the inbox offers, how many items the panel loads, and which events reach open pages. Configure the `inbox` section in PHP's published package file or `CenterConfig` in the Rust application. On Laravel Go, pass a function to `notifications.New` that changes the `*notifications.Config`.

::: code-group

```bash [Laravel PHP]
php artisan vendor:publish --tag=inertia-notifications-config
```

```rust [Laravel Rust]
use inertiaui_notifications::CenterConfig;

// Inside Application::configure().with_config(|config, _| { ... })
let center = config.section_mut::<CenterConfig>();
center.per_page = 20;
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
				cfg.PerPage = 20
			}),
		},
		// ...
	}
}
```

:::

| Option | Default | Description |
| --- | --- | --- |
| `per_page` | `20` | Notifications per page in the panel and on the full inbox page. |
| `broadcast_notifications` | `false` | Broadcast new arrivals to the user's open pages, subject to category throttling. Needs Laravel broadcasting and Echo. See [Broadcast Notifications](/notification-center/real-time-updates#broadcast-notifications). |
| `broadcast_changes` | `false` | Broadcast inbox actions and server-side changes to the user's other sessions. Needs Laravel broadcasting and Echo. See [Changes in Other Sessions](/notification-center/real-time-updates#changes-in-other-sessions). |
| `actions` | `['snooze', 'archive', 'mute']` | What users may do with their notifications besides reading them: `'snooze'`, `'archive'`, `'mute'`, and `'delete'`. See [Choosing the Actions](/notification-center/component#choosing-the-actions). |
| `selectable` | `true` | Let users select notifications to change them together. See [Selecting Notifications](/notification-center/component#selecting-notifications). |
| `category_filter` | No buttons | The categories and labels shown below the tabs. PHP also accepts `true` for all preference categories. See [Filtering by Category](/notification-center/component#filtering-by-category). |
| `tabs` | `[]` | Tabs that list the notifications of a category or with given data. See [Custom Tabs](/notification-center/component#custom-tabs). |
| `throttle` | `[]` | The most toasts, real-time arrivals, and pushes per user for each category. See [Throttling a Category](/notification-center/real-time-updates#throttling-a-category). |
| `broadcast_announcements` | `false` | Broadcast each published announcement to open pages. Needs Laravel broadcasting and Echo. See [Real-Time Updates](/notification-center/announcements#real-time-updates). |

On Laravel Go, each option is a field of `notifications.Config` with its name in Pascal case, such as `cfg.PerPage` and `cfg.BroadcastNotifications`.

PHP's storage options also include `table` (default `inbox_notifications`), `mutes_table` (`inbox_mutes`), `announcements_table` (`inbox_announcements`) and `announcement_states_table` (`inbox_announcement_states`). Set custom names before running migrations. The `model` option defaults to `InboxNotification::class`. To keep the tables on another database connection than the default, you may set the top-level `connection` option. See [Tenant Databases](/notification-center/teams-and-tenants#tenant-databases). Rust's migrations create fixed tables for notifications, announcements, state and mutes. Laravel Go's migrations create the same tables.

## The Shared Prop

Every Inertia page of a signed-in user receives a shared prop with the counts, the URL of the JSON endpoints, and the user's broadcast channel:

```json
{
    "inertiauiInbox": {
        "url": "/_inertia-notifications",
        "channel": "App.Models.User.1",
        "announcementsChannel": null,
        "allowedActions": ["snooze", "archive", "mute"],
        "selectable": true,
        "categoryFilter": { "comments": "Comments", "billing": "Billing" },
        "tabs": { "production": { "label": "Production", "category": "deployments", "data": { "environment": "production" } } },
        "pause": { "until": "2026-11-15T11:00:00+00:00", "presets": [30, 60, 120, "tomorrow"] },
        "push": { "publicKey": "BEl62iUYgUivxIkv69yViEuiBIa-Ib9-SkvMeAtA3LFgDzkrxZJjSgSnfckjBJuBkr3qBUYIHBQFLXYp5Nksh8U", "worker": "/_inertia-notifications/push/worker.js?v=8f3a1c2e9b7d4a60", "subscribed": true },
        "unread": 3,
        "unseen": 1,
        "latest": "2026-11-15T10:00:00+00:00",
        "latestIds": ["9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47"],
        "categories": { "billing": 2, "comments": 1 },
        "user": "4d1f0c6b2a9e8d7c5b3a1f0e9d8c7b6a",
        "revision": 1794775816339669
    }
}
```

The `allowedActions` and `selectable` keys hold the options of the configuration, and `categoryFilter` holds the categories of the `category_filter` option with their translated labels. The `categories` key holds the number of unread notifications in each category, and `tabs` holds the [custom tabs](/notification-center/component#custom-tabs) with their translated labels. The `announcementsChannel` key is `null` unless [`broadcast_announcements`](/notification-center/announcements#real-time-updates) is enabled.

The `pause` key holds the end of the user's [pause](/preferences/pausing) as `until`, or `null` while notifications are not paused, and the pause times as `presets`. The key itself is `null` while the application does not offer pausing.

The `push` key holds the setup of [web push](/notification-center/web-push): the VAPID `publicKey` that browsers subscribe with, the URL of the service `worker` with the version of its file, and whether the current browser has a push subscription of the user, as `subscribed`. The key is `null` while push is not enabled.

The browser uses the `latest`, `latestIds`, `user`, and `revision` keys to keep its notifications up to date. With a [context](/notification-center/teams-and-tenants) resolver, the prop also holds the opaque `context` key of the current context, or `null`.

Keep the shared prop at the top level, such as `notificationCounts`. Inertia omits nested shared props from partial reloads, including pages loaded by infinite scroll.

To rename the prop, change `shared_prop` in PHP or use the Rust toast-only wrapper `inertia_with_toasts::<User>` and insert `shared_inbox::<User>(request).await?` under the new key in your Inertia middleware. On Laravel Go, add `notifications.Shared(r)` under the new key in the share function of your `inertia.Middleware`. Pass the same name to `initNotifications`.

```js
initNotifications({ inbox: { prop: 'notificationCounts' } })
```

> [!WARNING] Disabling the shared prop
> The components use this prop to find the JSON endpoints. An application that renders none of them can use the Rust toast-only wrapper on its own or set `shared_prop` to `null` in PHP. On Laravel Go, leave `notifications.Shared` out of the share function.

## Pruning

Run a scheduled cleanup to delete notifications older than your retention period. PHP's `model:prune` reads `inbox.prune_after_days` (90 by default). In Rust, pass the cutoff in Unix seconds when calling `center.inbox.prune`. On Laravel Go, the package schedules the `inertia-notifications:prune` command daily. It deletes the notifications older than `cfg.PruneAfter`, which defaults to 90 days.

::: code-group

```php [Laravel PHP]
use Illuminate\Support\Facades\Schedule;
use InertiaUI\Notifications\Models\InboxNotification;

Schedule::command('model:prune', ['--model' => [InboxNotification::class]])->daily();
```

```rust [Laravel Rust]
// In your application's scheduled cleanup job.
let now = jiff::Timestamp::now().as_second();
center.inbox.prune(now, Some(now - 90 * 86_400)).await?;
```

```go [Laravel Go]
# import (
# 	"time"
#
# 	notifications "github.com/inertiaui/notifications/go"
# )
#
# func _(cfg *notifications.Config) {
cfg.PruneAfter = 90 * 24 * time.Hour
# }
```

:::

To retain old notifications, set `prune_after_days` to `null` in PHP or pass `None` as the Rust cutoff. On Laravel Go, set `cfg.PruneAfter` to zero. Expired announcements can still be pruned.
