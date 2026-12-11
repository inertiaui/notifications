---
title: Notification Center Setup
description: Store Laravel notifications in an inbox and show them in a bell with a panel. Set up storage, identify the recipient, share the inbox and register routes in Laravel PHP, Laravel Rust or Laravel Go.
---

<script setup>
import DocsExample from '../.vitepress/theme/components/DocsExample.vue'
import LiveInboxDemo from '../.vitepress/theme/components/LiveInboxDemo.vue'
</script>

# Notification Center Setup

The notification center gives each recipient a durable inbox, available in two places.

- The `NotificationCenter` component shows a bell that opens a panel with the list.
- The `NotificationList` component shows every notification on a [page of its own](/notification-center/notifications-page).

Both components share the same state, so a notification that the user reads in the panel also shows as read on the page. Users may choose which notifications they receive with the [notification preferences](/preferences/setup).

Before you continue, complete the [installation](/installation) steps.

## Run the Migration

Prepare storage for the inbox and the application’s user model. Every backend runs the package migrations with the rest of the app's migrations. PHP publishes them, and Rust's provider and the Go package register them. Run the app's migrations, which also create tables such as `users`.

::: code-group

```bash [Laravel PHP]
php artisan vendor:publish --tag=inertia-notifications-migrations
php artisan migrate
```

```bash [Laravel Rust]
# From your Laravel Rust application:
cargo run -- migrate
```

```bash [Laravel Go]
# From your Laravel Go application:
laravel migrate
```

:::

The PHP tag publishes the complete package schema, including tables for personal notifications, [muted threads](/notification-center/component#muting-threads) and [announcements](/notification-center/announcements). The Rust store and the Go package keep personal notifications and announcements in `iun_items` and each reader’s state in `iun_state`.

> [!WARNING] UUID and ULID keys
> In PHP, notifiable models with UUID or ULID keys need a change to the published migrations before you run them. In each migration, change `morphs('notifiable', ...)` to `uuidMorphs('notifiable', ...)` or `ulidMorphs('notifiable', ...)`, and keep the name of the index. These columns are in the `inbox_notifications`, `inbox_mutes`, `inbox_announcement_states`, `notification_preferences`, `notification_digest_items`, and `push_subscriptions` tables. The Rust store and the Go package use string recipient IDs for all key types.

## Identify the Recipient {#add-the-trait}

Identify the recipient on the model used by the session guard. PHP uses `HasInbox` alongside Laravel’s `Notifiable` trait. In Rust, implement `Receives<Inbox>` using the model’s morph type and authenticated ID. On Laravel Go, the type parameter of `notifications.New` names the user model, which needs no extra method. The Go package stores a user's notifications under the model's morph name and ID. Keep this identity stable across requests and queued deliveries.

::: code-group

```php [Laravel PHP]
use Illuminate\Notifications\Notifiable;
use InertiaUI\Notifications\Concerns\HasInbox;

class User extends Authenticatable
{
    use HasInbox, Notifiable;
}
```

```rust [Laravel Rust]
use inertiaui_notifications::{Inbox, InboxRoute};
use laravel::notification::Receives;

impl Receives<Inbox> for User {
    fn route(&self) -> Option<InboxRoute> {
        Some(InboxRoute::for_model(self))
    }
}
```

:::

On Laravel Go, an optional `InboxRoute` method on the user model scopes the user's notifications to a [team or tenant](/notification-center/teams-and-tenants) and lists the user's [announcement](/notification-center/announcements) audiences.

## Register the Routes

The panel reads and changes the signed-in user's inbox through [JSON endpoints](/notification-center/custom-interfaces#json-endpoints). PHP registers them in `routes/web.php`. Rust registers them when you add the [provider](/installation#run-the-install-command). Its web routes use the session guard. The service worker script for [Web Push](/notification-center/web-push) has a public route. On Laravel Go, the package registers the endpoints once you add it to the `Packages` of your application's options.

::: code-group

```php [Laravel PHP]
Route::inertiaNotifications();
```

```rust [Laravel Rust]
# use inertiaui_notifications::Notifications;
# builder
// On the application builder, as in Installation:
.with_providers(|providers| {
    providers.add(Notifications::<User>::default());
})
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
		Packages: []laravel.Package{notifications.New[models.User]()},

		// ...
	}
}
```

:::

The default prefix is `/_inertia-notifications`. To change it, pass the path to the PHP route macro or set the Rust provider's `CenterConfig` section. On Laravel Go, set `cfg.Prefix` to a static path. The PHP macro also accepts middleware names. In Rust, enforce additional policies such as verified email in your application's web middleware. On Laravel Go, the routes run the `web` middleware group, where you may enforce such policies.

::: code-group

```php [Laravel PHP]
Route::inertiaNotifications('account/notifications', ['auth', 'verified']);
```

```rust [Laravel Rust]
# builder
.with_config(|config, _| {
    config.section_mut::<inertiaui_notifications::CenterConfig>().prefix =
        "/account/notifications".into();
})
```

```go [Laravel Go]
# package bootstrap
#
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Prefix = "/account/notifications"
# }
```

:::

## Share the Inbox With Inertia

The bell reads its counts and API URL from the `inertiauiInbox` shared prop, including on partial reloads. Guests receive a null value. The PHP provider and the Rust `notifications::middleware` installed during [setup](/installation#run-the-install-command) supply this prop automatically. On Laravel Go, add `notifications.Shared` under `notifications.Prop` to the `share` function of the `inertia.Middleware` that `bootstrap/app.go` appends to the `web` group:

::: code-group

```go [Laravel Go]
# package bootstrap
#
# import (
# 	notifications "github.com/inertiaui/notifications/go"
# 	laravel "go.laravel.com"
# 	"go.laravel.com/auth"
# 	"go.laravel.com/config"
# 	"go.laravel.com/inertia"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
func Options() laravel.Options {
	return laravel.Options{
		// ...
		Middleware: func(m *laravel.Middleware, cfg *config.Config) {
			m.Web.Append(auth.Session[models.User]{})
			m.Web.Append(inertia.Middleware{
				Share:     share,
				ErrorPage: "Error",
			})
		},
	}
}

func share(r *web.Request) (inertia.Props, error) {
	return inertia.Props{
		"name":             config.From(r).App.Name,
		notifications.Prop: notifications.Shared(r),
	}, nil
}
```

:::

To use your own prop name, see [shared prop configuration](/notification-center/configuration#the-shared-prop).

## Render the Notification Center

Render the `NotificationCenter` component where the bell should appear in your persistent layout:

<DocsExample>
    <LiveInboxDemo />
</DocsExample>

::: code-group

```vue [Vue]
<script setup>
import { NotificationCenter, Toaster } from '@inertiaui/notifications-vue'
</script>

<template>
    <header>
        <!-- ... -->
        <NotificationCenter href="/notifications" />
    </header>
    <slot />
    <Toaster />
</template>
```

```jsx [React]
import { NotificationCenter, Toaster } from '@inertiaui/notifications-react'

export default function Layout({ children }) {
    return (
        <>
            <header>
                {/* ... */}
                <NotificationCenter href="/notifications" />
            </header>
            {children}
            <Toaster />
        </>
    )
}
```

:::

The `href` prop adds a link to [a page with every notification](/notification-center/notifications-page) at the bottom of the panel. You may leave it out when your application has no such page. To link the [digest mail](/preferences/digests#linking-to-your-pages) to the same page, set `digests.inbox_url` in PHP or `DigestMailOptions::inbox_url` in the Rust digest worker. Laravel Go doesn't send digests yet.
