---
title: Notification Center Setup
description: Store Laravel notifications in an inbox and show them in a bell with a panel. Set up storage, identify the recipient, share the inbox and register routes in Laravel PHP or Laravel Rust.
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

Prepare storage for the inbox and the application’s user model. PHP publishes package migrations that run with the rest of the app’s migrations. Rust’s provider creates or verifies its SQLite tables at boot. Run the app’s migrations for tables such as `users`.

::: code-group

```bash [Laravel PHP]
php artisan vendor:publish --tag=inertia-notifications-migrations
php artisan migrate
```

```bash [Laravel Rust]
# From your Laravel Rust application:
cargo run -- migrate
```

:::

The PHP tag publishes the complete package schema, including tables for personal notifications, [muted threads](/notification-center/component#muting-threads) and [announcements](/notification-center/announcements). The Rust store keeps personal notifications and announcements in `iun_items` and each reader’s state in `iun_state`.

> [!WARNING] UUID and ULID keys
> In PHP, notifiable models with UUID or ULID keys need a change to the published migrations before you run them. In each migration, change `morphs('notifiable', ...)` to `uuidMorphs('notifiable', ...)` or `ulidMorphs('notifiable', ...)`, and keep the name of the index. These columns are in the `inbox_notifications`, `inbox_mutes`, `inbox_announcement_states`, `notification_preferences`, `notification_digest_items`, and `push_subscriptions` tables. The Rust store uses string recipient IDs for all key types.

## Identify the Recipient {#add-the-trait}

Identify the recipient on the model used by the session guard. PHP uses `HasInbox` alongside Laravel’s `Notifiable` trait. In Rust, implement `Receives<Inbox>` using the model’s morph type and authenticated ID. Keep this identity stable across requests and queued deliveries.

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
use inertia_notifications_laravel::{Inbox, InboxRoute};
use laravel::notification::Receives;

impl Receives<Inbox> for User {
    fn route(&self) -> Option<InboxRoute> {
        Some(InboxRoute::for_model(self))
    }
}
```

:::

## Register the Routes

The panel reads and changes the signed-in user's inbox through [JSON endpoints](/notification-center/custom-interfaces#json-endpoints). PHP registers them in `routes/web.php`. Rust registers them when you add the [provider](/installation#run-the-install-command). Its web routes use the session guard. The service worker script for [Web Push](/notification-center/web-push) has a public route.

::: code-group

```php [Laravel PHP]
Route::inertiaNotifications();
```

```rust [Laravel Rust]
# use inertia_notifications_laravel::Notifications;
# builder
// On the application builder, as in Installation:
.with_providers(|providers| {
    providers.add(Notifications::<User>::sqlite());
})
```

:::

The default prefix is `/_inertia-notifications`. To change it, pass the path to the PHP route macro or set the Rust provider's `CenterConfig` section. The PHP macro also accepts middleware names. In Rust, enforce additional policies such as verified email in your application's web middleware.

::: code-group

```php [Laravel PHP]
Route::inertiaNotifications('account/notifications', ['auth', 'verified']);
```

```rust [Laravel Rust]
# builder
.with_config(|config, _| {
    config.section_mut::<inertia_notifications::CenterConfig>().prefix =
        "/account/notifications".into();
})
```

:::

## Share the Inbox With Inertia

The bell reads its counts and API URL from the `inertiauiInbox` shared prop, including on partial reloads. Guests receive a null value. The PHP provider and the Rust `notifications::middleware` installed during [setup](/installation#run-the-install-command) supply this prop automatically. To use your own prop name, see [shared prop configuration](/notification-center/configuration#the-shared-prop).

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

The `href` prop adds a link to [a page with every notification](/notification-center/notifications-page) at the bottom of the panel. You may leave it out when your application has no such page. To link the [digest mail](/preferences/digests#linking-to-your-pages) to the same page, set `digests.inbox_url` in PHP or `DigestMailOptions::inbox_url` in the Rust digest worker.
