---
title: Preferences Setup
description: Let users choose which categories of notifications they receive on each channel. Run the migration, list the categories and channels in the configuration, and render the NotificationPreferences component.
---

<script setup>
import DocsExample from '../.vitepress/theme/components/DocsExample.vue'
import LivePreferencesDemo from '../.vitepress/theme/components/LivePreferencesDemo.vue'
</script>

# Preferences Setup

Preferences let users choose which categories of notifications they receive on each channel, such as comments in the app but not by email. You list the categories and channels in the configuration, and the `NotificationPreferences` component shows a switch for each category and channel.

The settings page needs the notification center’s routes and shared inbox prop. Register `Route::inertiaNotifications` in Laravel PHP or the `Notifications<User>` service provider in Laravel Rust. In Laravel Go, the package registers the routes, and your Inertia middleware shares the prop with `notifications.Shared`. [Notification center setup](/notification-center/setup)

## Run the Migration

Create the preference table before accepting changes from the settings page. Publish and run the migrations in Laravel PHP. In Laravel Rust, register the provider for your [inbox recipient](/notification-center/setup) and run your migrations, which include the package's. In Laravel Go, add the package to the `Packages` of your application's options and run `laravel migrate`, which runs the package's migrations with yours.

::: code-group

```bash [Laravel PHP]
php artisan vendor:publish --tag=inertia-notifications-migrations
php artisan migrate
```

```rust [Laravel Rust]
use inertiaui_notifications::Notifications;
use laravel::Application;

let app = Application::configure().with_providers(|providers| {
    providers.add(Notifications::<User>::default());
});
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

> [!WARNING] UUID and ULID keys
> In PHP, notifiable models with UUID or ULID keys need a change to the published `notification_preferences` migration before you run it, as the [notification center setup](/notification-center/setup#run-the-migration) describes.

## List the Categories

Choose which notifications users can manage. For Laravel PHP, publish the configuration with `php artisan vendor:publish --tag=inertia-notifications-config` and edit `preferences`. For Laravel Rust, edit the provider’s `CenterConfig` section in your application’s configuration callback. For Laravel Go, change `cfg.Preferences` in the function that you pass to `notifications.New`. The default configuration already includes the inbox and mail channels.

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'preferences' => [
        'table' => 'notification_preferences',
        'channels' => [
            'inbox' => ['label' => 'In the app', 'via' => ['inbox', 'database', 'broadcast']],
            'mail' => ['label' => 'Email', 'via' => ['mail']],
        ],
        'categories' => [
            'comments' => ['label' => 'Comments', 'description' => 'Replies to the issues you follow.'],
            'billing' => ['label' => 'Billing', 'channels' => ['mail']],
            'security' => ['label' => 'Security', 'locked' => true],
            'product' => ['label' => 'Product updates', 'opt_in' => true],
        ],
    ],
];
```

```rust [Laravel Rust]
# let app = laravel::Application::configure();
use inertiaui_notifications::{CenterConfig, preferences::Category};

let app = app.with_config(|config, _| {
    let preferences = &mut config.section_mut::<CenterConfig>().preferences;
    preferences.categories.insert("comments".into(), Category {
        label: Some("Comments".into()), description: Some("Replies to the issues you follow.".into()),
        ..Default::default()
    });
    preferences.categories.insert("billing".into(), Category {
        label: Some("Billing".into()), channels: Some(vec!["mail".into()]),
        ..Default::default()
    });
    preferences.categories.insert("security".into(), Category {
        label: Some("Security".into()), locked: true, ..Default::default()
    });
    preferences.categories.insert("product".into(), Category {
        label: Some("Product updates".into()), opt_in: true, ..Default::default()
    });
});
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.Categories = append(cfg.Preferences.Categories,
	notifications.Category{Key: "comments", Label: "Comments", Description: "Replies to the issues you follow."},
	notifications.Category{Key: "billing", Label: "Billing", Channels: []string{"mail"}},
	notifications.Category{Key: "security", Label: "Security", Locked: true},
	notifications.Category{Key: "product", Label: "Product updates", OptIn: true},
)
# }
```

:::

The other preferences guides use `preferences` for this Rust configuration section. When building a center yourself, the same settings are available at `center.config.preferences`. Their Laravel Go examples change `cfg.Preferences` the same way.

Each configured channel adds a column of switches.

| Key | Description |
| --- | --- |
| `label` | The name displayed above the column. PHP defaults to the key. Rust takes the label as the first argument to `Channel::new`. Go reads the `Label` field of `notifications.PreferenceChannel`. |
| `via` | The delivery channel names controlled by this switch. PHP defaults to the channel key. In Rust, pass the names to `Channel::new` and use those names when checking external delivery. In Go, list them in the `Via` field and pass those names to `notifications.Decide`. |
| `global_switch` | Whether users may turn the channel off for [every category at once](/preferences/categories#turning-off-a-channel). Defaults to `true`. Go hides the switch with the `NoGlobalSwitch` field. |

With the configuration above, turning off **In the app** for comments skips the `inbox`, `database`, and `broadcast` channels of comment notifications, and so their [pushes](/notification-center/web-push#how-it-works) too. The package adds a **Push** channel while [web push](/notification-center/web-push#configuration) is enabled, unless one of your channels covers `push`.

The package reserves `*` for settings that apply across categories or channels. PHP migration columns allow up to 100 characters per key.

Each category adds a row. Its options determine how users can change delivery.

| Key | Description |
| --- | --- |
| `label` | The name of the category. Defaults to its key. |
| `description` | Text below the label. |
| `channels` | The channels that the category offers, as keys of `channels`. Defaults to every channel. |
| `group` | The key of the [group](/preferences/categories#grouping-categories) that the category shows in. |
| `locked` | Whether the category always sends, such as security alerts. Its switches show as on and disabled. |
| `opt_in` | Whether the category is an [opt-in category](/preferences/categories#opt-in-categories), which is off until the user turns it on. |
| `digest` | Whether users may receive the category in an [hourly, daily, or weekly digest](/preferences/digests). |

In Laravel Go, a category is a `notifications.Category` with its key in the `Key` field and these options as fields, such as `OptIn`. Its `Channels` field offers every channel while it's nil, and no channel when it's an empty slice.

Channel and category labels and descriptions pass through PHP’s translator or the Rust recipient’s `translate` callback. In Laravel Go, they pass through `cfg.Translate`. [Toast translations](/toasts/flashing-from-laravel#translation)

## Render the Component

Render the `NotificationPreferences` component on a settings page:

<DocsExample>
    <LivePreferencesDemo />
</DocsExample>

::: code-group

```vue [Vue]
<script setup>
import { NotificationPreferences } from '@inertiaui/notifications-vue'
</script>

<template>
    <h1>Notifications</h1>
    <div class="rounded-lg border">
        <NotificationPreferences />
    </div>
</template>
```

```jsx [React]
import { NotificationPreferences } from '@inertiaui/notifications-react'

export default function NotificationSettings() {
    return (
        <>
            <h1>Notifications</h1>
            <div className="rounded-lg border">
                <NotificationPreferences />
            </div>
        </>
    )
}
```

:::

The component renders a table without a border or background of its own, so it fits inside a card on your settings page.
