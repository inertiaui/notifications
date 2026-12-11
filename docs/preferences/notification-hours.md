---
title: Notification Hours
description: Let users choose the hours of each day when emails, toasts, and alerts reach them, while the notification center still shows each notification right away.
---

<script setup>
import DocsExample from '../.vitepress/theme/components/DocsExample.vue'
import LivePreferencesDemo from '../.vitepress/theme/components/LivePreferencesDemo.vue'
</script>

# Notification Hours

Notification hours let users choose the hours of each day when emails, toasts, and alerts may reach them, such as on weekdays during office hours. The notification center still stores each notification right away. Enable notification hours in the [preferences configuration](/preferences/setup#list-the-categories) to show the schedule in the preferences component.

<DocsExample>
    <LivePreferencesDemo example="notification-hours" />
</DocsExample>

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'notification_hours' => [
        'enabled' => true,
        'days' => [
            'monday' => ['07:00-22:00'],
            'tuesday' => ['07:00-22:00'],
            'wednesday' => ['07:00-22:00'],
            'thursday' => ['07:00-22:00'],
            'friday' => ['07:00-22:00'],
            'saturday' => ['07:00-22:00'],
            'sunday' => ['07:00-22:00'],
        ],
    ],
];
```

```rust [Laravel Rust]
// Each day defaults to 07:00–22:00.
preferences.notification_hours_enabled = true;
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
// Each day defaults to 07:00-22:00.
cfg.Preferences.NotificationHours.Enabled = true
# }
```

:::

The `NotificationPreferences` component then shows a **Notification hours** row below the categories, with a switch. Each day of the week has its own switch and the **From** and **Until** times of each range, with buttons to add and remove a range. Notification hours start off for every user, and the times are in the [timezone of each user](/preferences/digests#the-timezone-of-each-user). The user of the example above already changed their hours to 08:00-18:00 on weekdays, so the example shows them instead of the hours of the configuration.

Outside notification hours, held email waits for the scheduled digest delivery. Connect your mail channel to the digest rules and schedule delivery every minute. On Laravel Go, `notifications.Decide` holds the email and the package schedules the delivery. [Digest setup](/preferences/digests#setup)

## Configuration

Choose whether to offer notification hours and which ranges users see before they customize their week.

| Setting | Laravel PHP (`notification_hours`) | Laravel Rust (`center.config.preferences`) | Laravel Go (`cfg.Preferences.NotificationHours`) | Default |
| --- | --- | --- | --- | --- |
| Offer the schedule | `enabled` | `notification_hours_enabled` | `Enabled` | Off |
| Initial hours for each weekday | `days` | `days` | `Days` | `07:00-22:00` every day |

## Writing the Hours

The `days` option lists the seven days of the week by their lowercase English name. Each day holds a list of ranges in the 24-hour format, such as `'09:00-17:00'`:

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'notification_hours' => [
        'enabled' => true,
        'days' => [
            'monday' => ['08:00-12:00', '13:00-18:00'],
            'tuesday' => ['08:00-12:00', '13:00-18:00'],
            'wednesday' => ['08:00-12:00'],
            'thursday' => ['08:00-12:00', '13:00-18:00'],
            'friday' => ['08:00-12:00', '20:00-02:00'],
            'saturday' => [],
            'sunday' => ['00:00-00:00'],
        ],
    ],
];
```

```rust [Laravel Rust]
preferences.notification_hours_enabled = true;
for (day, ranges) in [
    ("monday", vec!["08:00-12:00", "13:00-18:00"]),
    ("tuesday", vec!["08:00-12:00", "13:00-18:00"]),
    ("wednesday", vec!["08:00-12:00"]),
    ("thursday", vec!["08:00-12:00", "13:00-18:00"]),
    ("friday", vec!["08:00-12:00", "20:00-02:00"]),
    ("saturday", vec![]),
    ("sunday", vec!["00:00-00:00"]),
] {
    preferences.days.insert(day.into(), ranges.into_iter().map(String::from).collect());
}
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.NotificationHours = notifications.NotificationHours{
	Enabled: true,
	Days: map[string][]string{
		"monday":    {"08:00-12:00", "13:00-18:00"},
		"tuesday":   {"08:00-12:00", "13:00-18:00"},
		"wednesday": {"08:00-12:00"},
		"thursday":  {"08:00-12:00", "13:00-18:00"},
		"friday":    {"08:00-12:00", "20:00-02:00"},
		"saturday":  {},
		"sunday":    {"00:00-00:00"},
	},
}
# }
```

:::

An empty list leaves a day without notification hours, such as `saturday` above. In Laravel Go, give that day an empty slice, because a day that `Days` leaves out or sets to nil starts with `07:00-22:00`. A range that ends at or before its start runs past midnight and ends the next day, so `20:00-02:00` on Friday lasts until 02:00 on Saturday, and `00:00-00:00` covers the whole day. Notification hours need a range on at least one day of the week.

## What Waits Outside Notification Hours

Outside their notification hours, the notifications of the categories in the configuration reach the user in the following way:

- The notification center stores each notification right away, and the bell counts it.
- The [channels that digests hold](/preferences/digests#which-channels-wait), such as mail, wait until the next notification hours start. Scheduled delivery combines them with any digest due at that time.
- The notification shows no toast, plays no [sound](/notification-center/browser-alerts#sound), shows no [desktop notification](/notification-center/browser-alerts#desktop-notifications), and sends no [web push](/notification-center/web-push#notification-hours-pausing-and-throttling), even during the user's own request. It still [arrives in real time](/notification-center/real-time-updates#broadcast-notifications), so the bell of an open page stays current.
- A digest whose time falls outside the notification hours waits until they start.

Locked categories, and notifications without a category in the configuration, send as usual, so a security alert still reaches the user at night. A notification that arrives outside the notification hours has a `quiet` key of `true`, which your own [`onArrival` callback](/notification-center/real-time-updates#running-code-on-arrival) may read.

Turning notification hours off makes emails that waited for those hours eligible for the next digest run.

To silence notifications for a while instead, such as during a meeting, users may [pause their notifications](/preferences/pausing). A pause and the notification hours [combine](/preferences/pausing#pauses-and-notification-hours).
