---
title: Digests
description: Offer hourly, daily and weekly notification digests in each recipient’s timezone, schedule delivery, and customize digest email.
---

# Digests

Digests let users receive a category of notifications once an hour, once a day, or once a week, instead of one email at a time. The bell still shows each notification right away, while the emails wait for one digest per user. Emails that arrive outside the user's [notification hours](/preferences/notification-hours), or while the user [paused their notifications](/preferences/pausing), wait the same way.

## Setup

Digests use the [preferences configuration](/preferences/setup#list-the-categories). Enable digests on each category that users may receive in a digest.

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'preferences' => [
        'categories' => [
            'comments' => ['label' => 'Comments', 'digest' => true],
            'reports' => ['label' => 'Weekly reports', 'channels' => ['mail'], 'digest' => true],
            'security' => ['label' => 'Security', 'locked' => true],
        ],
    ],
];
```

```rust [Laravel Rust]
use inertiaui_notifications::preferences::Category;

let categories = &mut preferences.categories;
categories.insert("comments".into(), Category {
    label: Some("Comments".into()), digest: true, ..Default::default()
});
categories.insert("reports".into(), Category {
    label: Some("Weekly reports".into()), channels: Some(vec!["mail".into()]),
    digest: true, ..Default::default()
});
categories.insert("security".into(), Category {
    label: Some("Security".into()), locked: true, ..Default::default()
});
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.Categories = []notifications.Category{
	{Key: "comments", Label: "Comments", Digest: true},
	{Key: "reports", Label: "Weekly reports", Channels: []string{"mail"}, Digest: true},
	{Key: "security", Label: "Security", Locked: true},
}
# }
```

:::

The `NotificationPreferences` component then shows a **Frequency** menu for each of these categories, starting at **Instantly**, followed by the [frequencies that you offer](#choosing-the-frequencies), such as **Hourly digest**. Locked categories, and categories without a channel that [digests hold](#which-channels-wait), get no menu. The menu is disabled while the user receives the category on none of those channels.

### Run the Migration

Store held deliveries before starting the scheduled sender. PHP’s published migrations create `notification_digest_items`. The Laravel Rust service provider registers the migration of `inertia_notification_digests`, which runs with your application's migrations. Register the provider once for the inbox, preferences and digests. The Laravel Go package registers the same migration, so `laravel migrate` creates the table.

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

```bash [Laravel Go]
# From your Laravel Go application:
laravel migrate
```

:::

> [!WARNING] UUID and ULID keys
> In PHP, notifiable models with UUID or ULID keys need a change to the published `notification_digest_items` migration before you run it, as the [notification center setup](/notification-center/setup#run-the-migration) describes.

### Schedule the Command

Run the digest sender every minute so email goes out when each recipient’s local delivery time arrives. Schedule the Artisan command in Laravel PHP. In Laravel Rust, schedule a task that calls `DigestQueue::send_due` and hands each batch to your mail transport. The Laravel Go package registers the `inertia-notifications:send-digests` command and schedules it every minute itself, so it runs once the application's scheduler runs.

::: code-group

```php [Laravel PHP]
use Illuminate\Support\Facades\Schedule;

Schedule::command('inertia-notifications:send-digests')
    ->everyMinute()
    ->withoutOverlapping();
```

```rust [Laravel Rust]
use inertiaui_notifications::NotificationCenter;
use laravel::container::Inject;

/// Send the notification digests that are due.
async fn send_digests(center: Inject<NotificationCenter>) -> laravel::Result<()> {
    let config = &center.config.preferences;
    let now = laravel::now().timestamp();
    center
        .digests
        .send_due(config, &center.inbox, now, |batch| async move {
            // Hand the batch to the transport of `batch.channel`, such as your mailer.
            Ok(())
        })
        .await?;
    Ok(())
}

# builder
// On the application builder:
.with_schedule(|schedule, _| {
    schedule.call(send_digests).every_minute().without_overlapping();
})
```

```bash [Laravel Go]
# The package schedules the command every minute. To send the due digests right away:
laravel inertia-notifications:send-digests
```

:::

The task uses the center's `PreferenceConfig`, the same as the web process. Give `send_due` a callback that hands each `DigestBatch` to the transport for its `owner` and `channel`. Return `Ok(())` after delivery or durable handoff and `Err(String)` on failure. Failed batches stay queued and appear in `DigestReport::failures`. Use the item IDs for idempotent retries.

The Laravel Go command loads each user with the package's user model and sends them a `notifications.Digest` notification for each channel, through your application's own notification channels. The digest mail goes to the address of the model's `MailAddress` method. A digest that fails stays held for the next run, and the command reports its error. Each run holds a lease on the notifications it sends and renews it while it sends, so two runs on different servers never send the same digest.

## Configuration

Choose the delivery channels, the frequencies recipients can select and the local time at which daily and weekly digests go out.

| Setting | Laravel PHP (`digests` section) | Laravel Rust (`center.config.preferences`) | Laravel Go (`cfg.Preferences`) | Default |
| --- | --- | --- | --- | --- |
| Channels eligible for a digest | `channels` | `digest_channels` | `DigestChannels` | Mail |
| Available frequencies | `frequencies` | `frequencies` | `Frequencies` | Hourly, daily, weekly |
| Daily and weekly delivery time | `time` | `digest_time` (`jiff::civil::Time`) | `DigestTime` (`"08:00"`) | 08:00 local |
| Weekly delivery day | `weekday` | `digest_weekday` (`jiff::civil::Weekday`) | `DigestWeekday` (`time.Weekday`) | Monday |

PHP’s `table` option defaults to `notification_digest_items` and must match its migration. The Rust store and the Go package use `inertia_notification_digests`. Configure a PHP digest sender with `notification`, pass a Rust sender to `send_due`, or change the Laravel Go mail with `cfg.DigestMail`. Each renderer accepts optional inbox and preferences URLs. [Linking to your pages](#linking-to-your-pages)

## Which Channels Wait

Choose the channels that users may receive in a digest, such as email. The inbox stores each notification immediately, keeping the bell current while those channels wait. Other channels follow their normal delivery rules.

For an external Rust channel, call `center.delivery_decision` before sending. Route the inbox through `center.deliver` using the same stable ID. A `Held` decision means the message is queued. A `Send` decision lets the job call its transport.

On Laravel Go, call `notifications.Decide` before you send an external channel, with the message that the notification center receives and its `ID`. A `notifications.DecisionHeld` decision means the digest holds the message, and `notifications.DecisionSend` lets the job send it. The digest leaves out a retracted notification only when the message has an `ID`.

Every backend applies the user’s channel choices, duplicate suppression and read-delay rules before holding a delivery. PHP’s digest listener obtains the message from `toInbox`. A PHP notification without that method follows its normal delivery path. [Duplicate suppression](/notification-center/sending-notifications#sending-a-notification-once) · [Waiting for a read](/notification-center/sending-notifications#waiting-for-a-read)

## When Digests Are Sent

Hourly digests go out at the start of the hour in the recipient’s timezone. Daily and weekly digests use the configured local time. If several frequencies are due on the same channel, the recipient receives a single digest.

An hour starts at a different minute in some timezones, so a user in `Asia/Kolkata` receives the hourly digest at half past the hour in UTC. A digest whose time falls outside the user's [notification hours](/preferences/notification-hours), or within a [pause](/preferences/pausing), waits until notifications reach the user again.

Changing a category’s frequency moves held notifications to the next digest of that frequency. Switching to **Instantly** makes them eligible for the next delivery run.

### Choosing the Frequencies

Users may choose an hourly, daily, or weekly digest for each category by default. To offer fewer frequencies, list the ones users may choose in the `frequencies` option:

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'digests' => [
        'frequencies' => ['daily', 'weekly'],
    ],
];
```

```rust [Laravel Rust]
use inertiaui_notifications::preferences::Frequency;

preferences.frequencies = vec![Frequency::Daily, Frequency::Weekly];
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.Frequencies = []notifications.Frequency{notifications.Daily, notifications.Weekly}
# }
```

:::

Users may always receive a category right away, so the menu starts with **Instantly** whatever you list. The responses of the [preferences endpoint](/preferences/custom-forms#json-endpoints) list the offered frequencies in their `frequencies` key, such as `["instant", "daily", "weekly"]`, for your own forms. The HTTP endpoint rejects an unoffered frequency with `422`. The PHP programmatic update ignores it, the Rust store returns `PreferenceError::Invalid`, and Go's `notifications.UpdatePreferences` returns an error. A user who chose a frequency that you stop offering receives the category right away until they choose another one.

### The Timezone of Each User

The component sends the browser’s timezone when a user changes a frequency or their notification hours. If the time on their profile should take precedence, register a timezone resolver. A PHP resolver receives the model. A Rust resolver receives the `Recipient::owner()` key and returns `Option<TimeZone>` synchronously. Laravel Go has no timezone resolver, so save the profile's timezone in the user's preferences instead, as the second example below shows. The component then saves the browser's timezone again with the user's next change of a frequency or their notification hours.

::: code-group

```php [Laravel PHP]
use App\Models\User;
use InertiaUI\Notifications\NotificationPreferences;

NotificationPreferences::resolveTimezoneUsing(fn (User $user): ?string => $user->timezone);
```

```rust [Laravel Rust]
use std::{collections::HashMap, sync::Arc};
use jiff::tz::TimeZone;

// Populate this map from your user records before registering the center.
let zones = HashMap::from([(recipient.owner(), TimeZone::get("Europe/Amsterdam")?)]);
center.config.preferences.resolve_timezone = Some(Arc::new(move |owner| {
    zones.get(owner).cloned()
}));
```

:::

An empty resolver result falls back to the saved browser timezone, then to the application default. The Rust fallback is `center.config.preferences.timezone`, and the Go fallback is `cfg.Preferences.Timezone`, both initially UTC.

An updated resolver affects future notifications. To move items already queued after a profile edit, PHP offers `Digest::reschedule`. In Rust, leave the resolver unset and persist the profile timezone through `PreferenceStore::update` when it changes. On Laravel Go, save it with `notifications.UpdatePreferences`. Updating stored preferences reschedules held items when the effective timezone changes.

::: code-group

```php [Laravel PHP]
use App\Models\User;
use InertiaUI\Notifications\Digest;

User::updated(function (User $user) {
    if ($user->wasChanged('timezone')) {
        Digest::reschedule($user, timezoneChanged: true);
    }
});
```

```rust [Laravel Rust]
use inertiaui_notifications::preferences::PreferenceUpdate;

// For rescheduling on profile edits, store the profile timezone in preferences
// and leave resolve_timezone unset. Run this when the profile change commits.
let update = PreferenceUpdate {
    timezone: Some("Europe/Amsterdam".into()), ..Default::default()
};
center.preferences_for(&recipient).update(update).await?;
```

```go [Laravel Go]
# import (
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, user models.User) error {
// Run this when the profile change commits.
_, err := notifications.UpdatePreferences(r, &user, notifications.PreferenceChange{
	Timezone: "Europe/Amsterdam",
})
# return err
# }
```

:::

## What the Digest Leaves Out

Delivery checks the recipient’s current preferences and inbox before preparing a digest. It skips these items.

- Notifications whose category the user turned off on the channel since they were held, also with the [channel switch](/preferences/categories#turning-off-a-channel).
- Notifications whose delivery was waiting for a read, once the recipient has read them. [Waiting for a read](/notification-center/sending-notifications#waiting-for-a-read)
- Notifications that previously had an inbox entry but were deleted or retracted. [Updating and retracting](/notification-center/reading-and-changing#updating-and-retracting-notifications)

Reading an item affects its digest only when that channel waits for a read. Updated inbox messages appear with their latest content, and multiple notifications collapsed into one inbox entry appear once. The sender skips an empty digest. [Collapsing notifications](/notification-center/sending-notifications#collapsing-notifications)

## The Digest Notification

A digest email lists the newest messages first within each category. Its subject includes the total, such as “You have 5 new notifications”. It includes local times, links to the original notifications, and a count for each category when several categories are present. The PHP Blade template and the Go view also display actor avatars or initials.

![The digest mail, which leads with 3 in Comments and 2 in Billing, and then lists the comments and the billing notifications under their own headings, each with an avatar or initials and a time](/screenshots/digest-mail.png)

Use the default renderer for HTML and plain text. Laravel PHP sends `InertiaUI\Notifications\Notifications\NotificationDigest` and translates its labels through the application’s `lang` JSON files. In Laravel Rust, call `DigestBatch::mail` with the recipient’s preferences and translated `InboxScope`. Fetch the preferences with `center.preferences.get(&batch.owner).await?` and use the same owner for the scope. Laravel Go sends the `notifications.Digest` notification, whose mail is a `notifications.DigestMail` that the package's `inertia-notifications::mail.digest` views render. Its labels go through `cfg.Translate`, with the recipient as the signed-in user.

### Linking to Your Pages

Give the email a link to the inbox, the preferences page, or both. Each link appears when its URL is set.

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'digests' => [
        // ...
        'inbox_url' => '/notifications',
        'preferences_url' => '/settings/notifications',
    ],
];
```

```rust [Laravel Rust]
use inertiaui_notifications::digest::DigestMailOptions;

let options = DigestMailOptions {
    app_name: "Acme", origin: &center.config.origin,
    inbox_url: Some("/notifications"),
    preferences_url: Some("/settings/notifications"),
};
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.DigestInboxURL = "/notifications"
cfg.DigestPreferencesURL = "/settings/notifications"
# }
```

:::

For links that depend on the recipient’s team, override the PHP notification’s URL methods, construct the Rust mail options inside the send callback, or set the links of each Laravel Go mail in `cfg.DigestMail`, which receives the recipient as a `*models.User`.

::: code-group

```php [Laravel PHP]
namespace App\Notifications;

use InertiaUI\Notifications\Notifications\NotificationDigest;

class TeamDigest extends NotificationDigest
{
    protected function inboxUrl(object $notifiable): ?string
    {
        return route('teams.notifications', $notifiable->currentTeam);
    }

    protected function preferencesUrl(object $notifiable): ?string
    {
        return route('teams.notification-preferences', $notifiable->currentTeam);
    }
}
```

```rust [Laravel Rust]
# let team_id = 1;
// Resolve the team for this batch's recipient in your sender.
let inbox = format!("/teams/{team_id}/notifications");
let preferences = format!("/teams/{team_id}/settings/notifications");
let options = inertiaui_notifications::digest::DigestMailOptions {
    app_name: "Acme", origin: &center.config.origin,
    inbox_url: Some(&inbox), preferences_url: Some(&preferences),
};
```

```go [Laravel Go]
# import (
# 	"context"
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# func _(cfg *notifications.Config) {
cfg.DigestMail = func(ctx context.Context, user any, mail *notifications.DigestMail) error {
	team := user.(*models.User).CurrentTeamID
	if team == nil {
		return nil
	}

	mail.InboxURL = fmt.Sprintf("/teams/%d/notifications", *team)
	mail.PreferencesURL = fmt.Sprintf("/teams/%d/settings/notifications", *team)

	return nil
}
# }
```

:::

In PHP, select your subclass with the `notification` option. In Rust, pass the recipient-specific options to `batch.mail`. Laravel Go makes a path in `InboxURL` and `PreferencesURL` an absolute URL of the application, and leaves out a link that isn't `http` or `https`.

### Changing the Mail

To change how digest messages look, publish the PHP Blade views, render the batch in the Rust delivery callback, or publish the Go views.

::: code-group

```bash [Laravel PHP]
php artisan vendor:publish --tag=inertia-notifications-views
```

```rust [Laravel Rust]
# use inertiaui_notifications::digest::{DigestBatch, DigestMailOptions};
# let batch = DigestBatch { owner: recipient.owner(), channel: "mail".into(), items: Vec::new() };
# let stored = center.preferences.get(&batch.owner).await?;
# let scope = center.scope(&recipient).await?;
# let options = DigestMailOptions { app_name: "Acme", origin: &center.config.origin, inbox_url: None, preferences_url: None };
// In the worker's send callback, render the batch for its owner.
let mail = batch.mail(&center.config.preferences, &stored, &scope, &options, jiff::Timestamp::now());
// mail.html and mail.text are the two parts to hand to your mail transport.
```

```bash [Laravel Go]
laravel vendor:publish inertia-notifications mail.digest
```

:::

The published Blade templates are `resources/views/vendor/inertia-notifications/mail/digest.blade.php` and `digest-text.blade.php`. The Rust renderer returns both bodies in `DigestMail`. The published Go views are `resources/views/vendor/inertia-notifications/mail/digest.html` and `digest.txt`, which receive the `notifications.DigestMail` as their data.

Customize the subject while keeping the default message layout.

::: code-group

```php [Laravel PHP]
namespace App\Notifications;

use Illuminate\Notifications\Messages\MailMessage;
use InertiaUI\Notifications\Notifications\NotificationDigest;

class AcmeDigest extends NotificationDigest
{
    protected function buildMailMessage(
        int $count,
        array $sections,
        ?string $inboxUrl,
        ?string $preferencesUrl,
    ): MailMessage {
        return parent::buildMailMessage($count, $sections, $inboxUrl, $preferencesUrl)
            ->subject(trans_choice('Your Acme digest: :count notification|Your Acme digest: :count notifications', $count));
    }
}
```

```rust [Laravel Rust]
# use inertiaui_notifications::digest::{DigestBatch, DigestMailOptions};
# let batch = DigestBatch { owner: recipient.owner(), channel: "mail".into(), items: Vec::new() };
# let stored = center.preferences.get(&batch.owner).await?;
# let scope = center.scope(&recipient).await?;
# let options = DigestMailOptions { app_name: "Acme", origin: &center.config.origin, inbox_url: None, preferences_url: None };
let mut mail = batch.mail(&center.config.preferences, &stored, &scope, &options, jiff::Timestamp::now());
let count = batch.items.len();
let noun = if count == 1 { "notification" } else { "notifications" };
mail.subject = format!("Your Acme digest: {count} {noun}");
```

```go [Laravel Go]
# import (
# 	"context"
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
# )
#
# func _(cfg *notifications.Config) {
cfg.DigestMail = func(ctx context.Context, user any, mail *notifications.DigestMail) error {
	noun := "notifications"
	if mail.Count == 1 {
		noun = "notification"
	}
	mail.Subject = fmt.Sprintf("Your Acme digest: %d %s", mail.Count, noun)

	return nil
}
# }
```

:::

Each section groups the newest messages first and follows the configured order of categories. The PHP view receives translated messages with the avatar, initials and formatted time. A Rust `DigestBatch` carries the stored message data, category and creation time for your renderer. A Go `DigestItem` holds the translated title and body, the absolute URLs, the avatar or initials, and the formatted time.

To use your own template, read the messages from each category section. PHP’s `messages('mail')` returns the channel’s messages oldest first in the preferred locale. Rust’s `sections` returns the category label and its messages newest first. Go's `DigestMail.Sections` holds each category's `Label` and its `Items`, newest first. In the example, `render_digest_template` is your application’s HTML renderer. Escape notification titles and other user-provided content in your template. Go's `html/template` views escape them for you.

::: code-group

```php [Laravel PHP]
namespace App\Notifications;

use Illuminate\Notifications\Messages\MailMessage;
use InertiaUI\Notifications\Notifications\NotificationDigest;

class DailyDigest extends NotificationDigest
{
    public function toMail(object $notifiable): MailMessage
    {
        return (new MailMessage)
            ->subject('Your Acme digest')
            ->markdown('mail.digest', ['messages' => $this->messages('mail')]);
    }
}
```

```rust [Laravel Rust]
# use inertiaui_notifications::digest::{DigestBatch, DigestMailOptions};
# let batch = DigestBatch { owner: recipient.owner(), channel: "mail".into(), items: Vec::new() };
let sections = batch.sections(&center.config.preferences);
let html = render_digest_template(&sections);
```

```go [Laravel Go]
# import (
# 	"context"
#
# 	notifications "github.com/inertiaui/notifications/go"
# )
#
# func _(cfg *notifications.Config) {
// resources/views/mail/acme-digest.html and acme-digest.txt read the mail's .Sections.
cfg.DigestMail = func(ctx context.Context, user any, mail *notifications.DigestMail) error {
	mail.Subject = "Your Acme digest"
	mail.View = "mail.acme-digest"
	mail.TextView = "mail.acme-digest"

	return nil
}
# }
```

:::

For another delivery channel, add its preference key to the digest channels and provide a sender. A PHP digest notification can implement `ShouldQueue` and provide channel methods such as `toVonage`. A Rust worker dispatches by `DigestBatch::channel`. On Laravel Go, return the channel's message from `cfg.DigestMessage`, which receives the channel and its notifications, oldest first:

```go
# import (
# 	"context"
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/sms"
# )
#
# func _(cfg *notifications.Config) {
cfg.Preferences.DigestChannels = []string{"mail", "sms"}
cfg.DigestMessage = func(ctx context.Context, user any, channel string, items []notifications.DigestItem) (any, error) {
	return sms.Text{Body: fmt.Sprintf("You have %d new notifications.", len(items))}, nil
}
# }
```
