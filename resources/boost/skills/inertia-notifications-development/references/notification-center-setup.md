<!-- Generated from docs/notification-center/setup.md with `pnpm docs:guide`. Edit the docs instead. -->

# Notification Center Setup

The notification center gives each recipient a durable inbox, available in two places.

- The `NotificationCenter` component shows a bell that opens a panel with the list.
- The `NotificationList` component shows every notification on a [page of its own](notification-center-notifications-page.md).

Both components share the same state, so a notification that the user reads in the panel also shows as read on the page. Users may choose which notifications they receive with the [notification preferences](preferences-setup.md).

Before you continue, complete the [installation](installation.md) steps.

## Run the Migration

Prepare storage for the inbox and the application’s user model. Both backends run the package migrations with the rest of the app's migrations. PHP publishes them, and Rust's provider registers them. Run the app's migrations, which also create tables such as `users`.

**Laravel PHP**

```bash
php artisan vendor:publish --tag=inertia-notifications-migrations
php artisan migrate
```

**Laravel Rust**

```bash
# From your Laravel Rust application:
cargo run -- migrate
```

The PHP tag publishes the complete package schema, including tables for personal notifications, [muted threads](notification-center-component.md#muting-threads) and [announcements](notification-center-announcements.md). The Rust store keeps personal notifications and announcements in `iun_items` and each reader’s state in `iun_state`.

> [!WARNING] UUID and ULID keys
> In PHP, notifiable models with UUID or ULID keys need a change to the published migrations before you run them. In each migration, change `morphs('notifiable', ...)` to `uuidMorphs('notifiable', ...)` or `ulidMorphs('notifiable', ...)`, and keep the name of the index. These columns are in the `inbox_notifications`, `inbox_mutes`, `inbox_announcement_states`, `notification_preferences`, `notification_digest_items`, and `push_subscriptions` tables. The Rust store uses string recipient IDs for all key types.

<a id="add-the-trait"></a>

## Identify the Recipient

Identify the recipient on the model used by the session guard. PHP uses `HasInbox` alongside Laravel’s `Notifiable` trait. In Rust, implement `Receives<Inbox>` using the model’s morph type and authenticated ID. Keep this identity stable across requests and queued deliveries.

**Laravel PHP**

```php
use Illuminate\Notifications\Notifiable;
use InertiaUI\Notifications\Concerns\HasInbox;

class User extends Authenticatable
{
    use HasInbox, Notifiable;
}
```

**Laravel Rust**

```rust
use inertiaui_notifications::{Inbox, InboxRoute};
use laravel::notification::Receives;

impl Receives<Inbox> for User {
    fn route(&self) -> Option<InboxRoute> {
        Some(InboxRoute::for_model(self))
    }
}
```

## Register the Routes

The panel reads and changes the signed-in user's inbox through [JSON endpoints](notification-center-custom-interfaces.md#json-endpoints). PHP registers them in `routes/web.php`. Rust registers them when you add the [provider](installation.md#run-the-install-command). Its web routes use the session guard. The service worker script for [Web Push](notification-center-web-push.md) has a public route.

**Laravel PHP**

```php
Route::inertiaNotifications();
```

**Laravel Rust**

```rust
// On the application builder, as in Installation:
.with_providers(|providers| {
    providers.add(Notifications::<User>::default());
})
```

The default prefix is `/_inertia-notifications`. To change it, pass the path to the PHP route macro or set the Rust provider's `CenterConfig` section. The PHP macro also accepts middleware names. In Rust, enforce additional policies such as verified email in your application's web middleware.

**Laravel PHP**

```php
Route::inertiaNotifications('account/notifications', ['auth', 'verified']);
```

**Laravel Rust**

```rust
.with_config(|config, _| {
    config.section_mut::<inertiaui_notifications::CenterConfig>().prefix =
        "/account/notifications".into();
})
```

## Share the Inbox With Inertia

The bell reads its counts and API URL from the `inertiauiInbox` shared prop, including on partial reloads. Guests receive a null value. The PHP provider and the Rust `notifications::middleware` installed during [setup](installation.md#run-the-install-command) supply this prop automatically. To use your own prop name, see [shared prop configuration](notification-center-configuration.md#the-shared-prop).

## Render the Notification Center

Render the `NotificationCenter` component where the bell should appear in your persistent layout:

```vue
<!-- Vue -->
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

```jsx
// React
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

The `href` prop adds a link to [a page with every notification](notification-center-notifications-page.md) at the bottom of the panel. You may leave it out when your application has no such page. To link the [digest mail](preferences-digests.md#linking-to-your-pages) to the same page, set `digests.inbox_url` in PHP or `DigestMailOptions::inbox_url` in the Rust digest worker.
