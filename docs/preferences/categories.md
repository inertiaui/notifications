---
title: Categories and Channels
description: Make categories opt-in, group them under headings, let users turn off a channel for every category, and see which notifications Laravel sends or skips.
---

# Categories and Channels

Choose which notifications appear as rows on the settings page and which delivery channels each row controls. For example, users might keep comment notifications in the app while turning off comment emails.

## Opt-In Categories

Use the [preferences configuration](/preferences/setup#list-the-categories) to define categories, groups, and channels. Most categories start on. Set `opt_in` to offer a category such as product news only to users who choose it. In Laravel Go, set the category's `OptIn` field.

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'preferences' => [
        'categories' => [
            'product' => ['label' => 'Product updates', 'description' => 'New features and tips.', 'opt_in' => true],
        ],
    ],
];
```

```rust [Laravel Rust]
use inertiaui_notifications::preferences::Category;

preferences.categories.insert("product".into(), Category {
    label: Some("Product updates".into()),
    description: Some("New features and tips.".into()),
    opt_in: true,
    ..Default::default()
});
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.Categories = append(cfg.Preferences.Categories, notifications.Category{
	Key:         "product",
	Label:       "Product updates",
	Description: "New features and tips.",
	OptIn:       true,
})
# }
```

:::

Its switches show as off until the user turns them on. Adding or removing `opt_in` later only changes the switches that a user never changed.

A locked category always sends, so `locked` wins over `opt_in`.

## Grouping Categories

Give each category a `group` key to collect related switches under a heading, such as **Activity** or **Account**.

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'preferences' => [
        'groups' => [
            'activity' => ['label' => 'Activity', 'description' => 'What happens in your projects.'],
            'account' => ['label' => 'Account'],
        ],
        'categories' => [
            'comments' => ['label' => 'Comments', 'group' => 'activity'],
            'deployments' => ['label' => 'Deployments', 'group' => 'activity'],
            'billing' => ['label' => 'Billing', 'group' => 'account'],
            'security' => ['label' => 'Security', 'locked' => true, 'group' => 'account'],
        ],
    ],
];
```

```rust [Laravel Rust]
use inertiaui_notifications::preferences::{Category, Group};

preferences.groups.insert("activity".into(), Group {
    label: Some("Activity".into()), description: Some("What happens in your projects.".into()),
});
preferences.groups.insert("account".into(), Group { label: Some("Account".into()), description: None });
for (key, label, group, locked) in [
    ("comments", "Comments", "activity", false),
    ("deployments", "Deployments", "activity", false),
    ("billing", "Billing", "account", false),
    ("security", "Security", "account", true),
] {
    preferences.categories.insert(key.into(), Category {
        label: Some(label.into()), group: Some(group.into()), locked, ..Default::default()
    });
}
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.Groups = append(cfg.Preferences.Groups,
	notifications.Group{Key: "activity", Label: "Activity", Description: "What happens in your projects."},
	notifications.Group{Key: "account", Label: "Account"},
)
cfg.Preferences.Categories = append(cfg.Preferences.Categories,
	notifications.Category{Key: "comments", Label: "Comments", Group: "activity"},
	notifications.Category{Key: "deployments", Label: "Deployments", Group: "activity"},
	notifications.Category{Key: "billing", Label: "Billing", Group: "account"},
	notifications.Category{Key: "security", Label: "Security", Locked: true, Group: "account"},
)
# }
```

:::

The component shows each group's categories below a heading with the group's label and description, translated like those of categories. Categories without a group come first, followed by the groups in the order of the `groups` key. A group that the `groups` key does not list comes last, labeled with its key.

Grouping affects the settings page. Delivery still follows each category’s channel choices.

## Turning Off a Channel

Users may also turn a channel off for every category at once, such as all email. The component shows these switches in an **All notifications** row above the categories.

While a channel is off, the package skips it for every category except the locked ones. The other switches in that column show as off and disabled, and return to their previous state once the user turns the channel back on.

The channel switches only cover the categories in the configuration. A notification without a listed category, such as a password reset, still sends while its channel is off.

A channel offers its global switch by default. Set `global_switch` to `false` to keep only the per-category switches. In Laravel Go, set the channel's `NoGlobalSwitch` field to `true`.

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'preferences' => [
        'channels' => [
            'inbox' => ['label' => 'In the app', 'via' => ['inbox', 'database', 'broadcast'], 'global_switch' => false],
            'mail' => ['label' => 'Email', 'via' => ['mail']],
        ],
    ],
];
```

```rust [Laravel Rust]
if let Some(inbox) = preferences.channels.get_mut("inbox") {
    inbox.global_switch = false;
}
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.Channels = []notifications.PreferenceChannel{
	{Key: "inbox", Label: "In the app", Via: []string{"inbox", "database", "broadcast"}, NoGlobalSwitch: true},
	{Key: "mail", Label: "Email", Via: []string{"mail"}},
}
# }
```

:::

The component leaves out the **All notifications** row when no channel has the switch.

## Which Notifications Are Sent

Check the recipient’s category and channel choices when a notification is about to send. A disabled channel is skipped while the notification’s other channels continue.

Laravel PHP checks `NotificationSending` and reads the category from the notification. Laravel Rust’s inbox channel checks the `InboxMessage` category. Laravel Go's inbox channel checks the `Category` of the `notifications.Message`. Set the category when constructing the notification.

::: code-group

```php [Laravel PHP]
class PaymentFailed extends Notification
{
    public function notificationCategory(object $notifiable): ?string
    {
        return 'billing';
    }
}
```

```rust [Laravel Rust]
use inertiaui_notifications::{InboxDelivery, InboxMessage};

let payment_failed = InboxDelivery::new(
    "PaymentFailed",
    InboxMessage::new("Payment failed").category("billing"),
);
```

```go [Laravel Go]
# package notifications
#
# import (
# 	"context"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/notification"
#
# 	"app/models"
# )
#
type PaymentFailed struct{}

func (n PaymentFailed) Messages(ctx context.Context, user *models.User) (notification.Messages, error) {
	return notification.Messages{
		Channels: []any{notifications.Message{
			Title:    "Payment failed",
			Category: "billing",
		}},
	}, nil
}
```

:::

For a PHP notification, `notificationCategory` takes precedence over its `toInbox` message. Read the selected key with `NotificationPreferences::category($notifiable, $notification)`. In a Rust mail job, call `center.delivery_decision` with that message and its delivery ID. Send mail on `Send`. A `Disabled` decision skips the channel, and `Held` means the digest queue already has the message. [Routing digest channels](/preferences/digests#which-channels-wait)

In Laravel Go, call `notifications.Decide` with that message and the channel name, such as `mail`, before you send the mail. Send it only on `notifications.DecisionSend`. A `notifications.DecisionDisabled` decision skips the channel, and `notifications.DecisionHeld` means the digest already holds the message.

> [!WARNING] Building a PHP inbox message
> PHP calls the `toInbox` method for each channel to read the category, so keep that method free of side effects.

The preference check allows delivery in these cases. Other delivery rules, such as a thread mute, still apply.

- It has no category, or a category that the configuration does not list.
- Its category is locked.
- No configured preference channel covers the delivery channel, such as `slack` in the configuration above.
- The category does not offer the channel, such as **In the app** for billing in the configuration of the [setup](/preferences/setup#list-the-categories).

PHP also permits on-demand recipients and other objects outside Eloquent. In Rust the preference store identifies a recipient by the owner key returned by `Recipient::owner()`. In Go the package identifies a recipient by the morph name and ID of the user model.

A notification in a [thread that the user muted](/notification-center/component#muting-threads) sends none of its channels, unless it mentions the user or its category is locked.
