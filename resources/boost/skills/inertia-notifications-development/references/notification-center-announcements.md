<!-- Generated from docs/notification-center/announcements.md with `pnpm docs:guide`. Edit the docs instead. -->

# Announcements

You may show one message to many users, such as a maintenance window or a new feature, by publishing an announcement. The package stores an announcement once, so users who sign up after you publish it see it too:

**Laravel PHP**

```php
use InertiaUI\Notifications\Announcement;

Announcement::make('Scheduled maintenance on Sunday')
    ->body('The app is read-only from 02:00 to 03:00 UTC.')
    ->action('Status page', '/status')
    ->expiresAt(now()->next('Monday'))
    ->publish();
```

**Laravel Rust**

```rust
use inertiaui_notifications::{Announcement, ToastAction};
use laravel::time::Timestamp;

let end: Timestamp = "2027-01-11T00:00:00Z".parse()?;
let id = Announcement::new("Scheduled maintenance on Sunday")
    .body("The app is read-only from 02:00 to 03:00 UTC.")
    .try_action(ToastAction::new("Status page").url("/status"))?
    .expires_at(end)
    .publish().await?;
```

```go
// Laravel Go
package announcements

import (
	"time"

	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/web"
)

func Store(r *web.Request) *web.Response {
	end := time.Date(2027, time.January, 11, 0, 0, 0, 0, time.UTC)

	_, err := notifications.Announcement{
		Message: notifications.Message{
			Title: "Scheduled maintenance on Sunday",
			Body:  "The app is read-only from 02:00 to 03:00 UTC.",
			Actions: []*notifications.Action{
				notifications.NewAction("Status page").URL("/status"),
			},
		},
		ExpiresAt: end,
	}.Publish(r)
	if err != nil {
		return web.Fail(err)
	}

	return web.Back()
}
```

The bell counts the announcement, and users read, archive, snooze, and select it like a notification.

An announcement can include the same [message content](notification-center-sending-notifications.md) as a personal notification, including a body, icon, image, URL and action buttons. Use [translation keys](notification-center-sending-notifications.md#translation) for titles, bodies and action labels that should appear in the reader’s language.

**Laravel PHP**

```php
use InertiaUI\Notifications\Announcement;
use InertiaUI\Notifications\ToastAction;

Announcement::make('announcements.maintenance', ['day' => 'Sunday'])
    ->action(ToastAction::make('announcements.status')->url('/status'))
    ->publish();
```

**Laravel Rust**

```rust
use inertiaui_notifications::{Announcement, InboxMessage, ToastAction};

let message = InboxMessage::new("announcements.maintenance")
    .title_param("day", "Sunday")
    .try_action(ToastAction::new("announcements.status").url("/status"))?;
Announcement::from(message).publish().await?;
```

```go
// Laravel Go
_, err := notifications.Announcement{
	Message: notifications.Message{
		Title:   "announcements.maintenance",
		Replace: map[string]any{"day": "Sunday"},
		Actions: []*notifications.Action{
			notifications.NewAction("announcements.status").URL("/status"),
		},
	},
}.Publish(r)
```

Announcements appear in the inbox. Reserve [action results](notification-center-reading-and-changing.md#action-results) for personal notifications. Publishing an announcement with a result action raises an exception in PHP and returns an error in Laravel Rust and Laravel Go. On Laravel Go, the `Key`, `Once`, `Collapse`, `Mention`, `UnlessReadWithin` and `WaitingChannels` fields of the message only apply to personal notifications, and `Publish` returns an error for them as well.

## Audiences

An announcement is visible to every signed-in user by default. To limit who can see it, define an audience such as administrators or paid plans. PHP evaluates an audience callback, and Rust reads audience keys from the authenticated user's `Recipient`. Laravel Go reads them from the `Audiences` of the `notifications.Route` that the user model's `InboxRoute` method returns.

**Laravel PHP**

```php
use App\Models\User;
use InertiaUI\Notifications\Announcement;

// In the boot() method of your AppServiceProvider
Announcement::defineAudience('admins', fn (User $user): bool => $user->is_admin);
Announcement::defineAudience('plan', fn (User $user, string ...$plans): bool => in_array($user->plan, $plans, true));
```

**Laravel Rust**

```rust
// In the authenticated user's Receives<Inbox>::route implementation.
let mut route = InboxRoute::for_model(self);
if self.is_admin {
    route = route.audience("admins");
}
if matches!(self.plan.as_str(), "pro" | "team") {
    route = route.audience("paid-plans");
}
Some(route)
```

```go
// Laravel Go
// models/user.go
func (u User) InboxRoute() notifications.Route {
	var route notifications.Route
	if u.IsAdmin {
		route.Audiences = append(route.Audiences, "admins")
	}
	if u.Plan == "pro" || u.Plan == "team" {
		route.Audiences = append(route.Audiences, "paid-plans")
	}

	return route
}
```

A PHP audience callback must return `true` or `false`. Any other result, such as `null`, `1`, or a collection, throws a `LogicException`, so a mistake in a callback never shows an announcement to users outside its audience. You should cast attributes such as `is_admin` to `boolean` on the model, since the database may return them as integers.

Publish the announcement with the key for its intended audience.

**Laravel PHP**

```php
use InertiaUI\Notifications\Announcement;

Announcement::make('Pro plans now include 10 seats')
    ->audience('plan', 'pro', 'team')
    ->publish();
```

**Laravel Rust**

```rust
use inertiaui_notifications::Announcement;

Announcement::new("Pro plans now include 10 seats")
    .audience("paid-plans")
    .publish().await?;
```

```go
// Laravel Go
_, err := notifications.Announcement{
	Message:  notifications.Message{Title: "Pro plans now include 10 seats"},
	Audience: "paid-plans",
}.Publish(r)
```

Keep reusable membership rules in your application, such as a check for an active trial. In PHP the service container can resolve an invokable audience class.

**Laravel PHP**

```php
namespace App\Audiences;

use App\Models\User;

class TrialUsers
{
    public function __invoke(User $user): bool
    {
        return $user->onTrial();
    }
}
```

**Laravel Rust**

```rust
// Inside Receives<Inbox>::route. The user model owns the on_trial() rule.
let route = InboxRoute::for_model(self);
Some(if self.on_trial() { route.audience("trial") } else { route })
```

```go
// Laravel Go
// models/user.go, next to the user model's OnTrial method.
func (u User) InboxRoute() notifications.Route {
	if u.OnTrial() {
		return notifications.Route{Audiences: []string{"trial"}}
	}

	return notifications.Route{}
}
```

**Laravel PHP**

```php
use App\Audiences\TrialUsers;
use InertiaUI\Notifications\Announcement;

Announcement::make('Your trial includes every feature')
    ->audience(TrialUsers::class)
    ->publish();
```

**Laravel Rust**

```rust
use inertiaui_notifications::Announcement;

Announcement::new("Your trial includes every feature")
    .audience("trial")
    .publish().await?;
```

```go
// Laravel Go
_, err := notifications.Announcement{
	Message:  notifications.Message{Title: "Your trial includes every feature"},
	Audience: "trial",
}.Publish(r)
```

Membership is checked on every read. Users who join later see the announcement, and users who leave the audience lose access. A removed audience has no members. PHP callbacks can restrict membership by model type, including `self` or `parent` in a model. PHP audience parameters may not contain commas.

> [!WARNING] Keep audiences fast
> Every Inertia page of a signed-in user checks the audiences of the announcements that have not expired. Read what an audience needs from the user model or a cached value instead of running slow queries.

## Expiry

Set an expiry to remove an announcement from every notification center, including the **Archived** tab. Open lists drop it on their next update. Without an expiry the announcement stays until it is deleted or pruned.

Schedule a cleanup to delete expired announcements and those older than the [retention period](notification-center-configuration.md#pruning). Include announcements in the PHP pruning command or call the Rust store's cleanup from a scheduled job. On Laravel Go, the package schedules the `inertia-notifications:prune` command daily, which deletes expired announcements, and the notifications and announcements older than `cfg.PruneAfter`.

**Laravel PHP**

```php
use Illuminate\Support\Facades\Schedule;
use InertiaUI\Notifications\Models\InboxAnnouncement;
use InertiaUI\Notifications\Models\InboxNotification;

Schedule::command('model:prune', [
    '--model' => [InboxNotification::class, InboxAnnouncement::class],
])->daily();
```

**Laravel Rust**

```rust
// Run in a scheduled job. The cutoff and current time are Unix seconds.
let now = jiff::Timestamp::now().as_second();
center.inbox.prune(now, Some(now - 90 * 86_400)).await?;
```

## Read and Archived State

Each user reads, archives, snoozes, and marks an announcement as seen for themselves. The first change creates a per-user state row in PHP's `inbox_announcement_states` table, or in the `iun_state` table of Laravel Rust and Laravel Go.

The bulk actions, such as **Mark all as read**, and the [selection bar](notification-center-component.md#selecting-notifications) include announcements. A snoozed announcement returns to its old place once the snooze ends, since the [unsnooze command](notification-center-component.md#snoozing) only brings back notifications. With the `delete` [action](notification-center-component.md#choosing-the-actions), deleting an announcement only removes it for that user.

## Showing Announcements

Each announcement has the [fields of a notification](notification-center-custom-markup.md#custom-item-markup), with `type` set to `announcement`, `announcement` set to `true`, and its expiry in `expiresAt`. Its list item has a `data-announcement` attribute for styling:

```css
[data-inbox-item][data-announcement] {
    background-color: var(--color-amber-50);
}
```

An announcement without an icon shows the `announcement` [icon](icons.md#replacing-the-built-in-icons), a megaphone. Screen readers hear the `inbox_announcement` [translation](translations.md#notification-center) before its title. A [custom item](notification-center-custom-markup.md#custom-item-markup) may check the `announcement` field:

```vue
<!-- Vue -->
<NotificationCenter>
    <template #item="itemProps">
        <AnnouncementBanner v-if="itemProps.item.announcement" :item="itemProps.item" />
        <NotificationItem v-else v-bind="itemProps" />
    </template>
</NotificationCenter>
```

```jsx
// React
<NotificationCenter
    renderItem={(item, now, props) => (item.announcement ? <AnnouncementBanner item={item} /> : <NotificationItem {...props} />)}
/>
```

## Categories and Tabs

An announcement with a `category` shows in that category of the [category filter](notification-center-component.md#filtering-by-category), and in the [custom tabs](notification-center-component.md#custom-tabs) whose category and `data` values it matches. The `with` method sets the data that the tabs compare. On Laravel Go, the `Data` field of the announcement's `Message` sets it.

The announcement also follows the user's [preferences](preferences-setup.md) of its category for the `inbox` channel, including opt-in and locked categories.

## Teams and Tenants

Set a [context](notification-center-teams-and-tenants.md) to show an announcement only while the recipient is viewing a particular team or tenant.

**Laravel PHP**

```php
use InertiaUI\Notifications\Announcement;

Announcement::make('Your team now has a shared inbox')
    ->for($team)
    ->publish();
```

**Laravel Rust**

```rust
use inertiaui_notifications::Announcement;

Announcement::new("Your team now has a shared inbox")
    .context(format!("team:{}", team.id))
    .publish().await?;
```

```go
// Laravel Go
_, err := notifications.Announcement{
	Message: notifications.Message{
		Title:   "Your team now has a shared inbox",
		Context: "team:" + strconv.FormatInt(team.ID, 10),
	},
}.Publish(r)
```

A contextual announcement appears when its context matches the recipient’s current context. An announcement without a context appears in every context.

## Real-Time Updates

Users see a new announcement on their next Inertia visit or [polling](notification-center-real-time-updates.md#polling) request. You may show it on open pages right away with the `broadcast_announcements` option, which uses the setup of [broadcast notifications](notification-center-real-time-updates.md#broadcast-notifications):

**Laravel PHP**

```php
// config/inertia-notifications.php

return [
    'inbox' => [
        // ...
        'broadcast_announcements' => true,
    ],
];
```

**Laravel Rust**

```rust
use inertiaui_notifications::ANNOUNCEMENTS_CHANNEL;
use laravel::auth::Authenticated;

// In the application's with_config callback.
config.section_mut::<CenterConfig>().broadcast_announcements = true;

// In routing.channels, alongside the private channel for each recipient.
channels.private(ANNOUNCEMENTS_CHANNEL, |_: Authenticated<User>| async { true });
```

```go
// Laravel Go
cfg.BroadcastAnnouncements = true
```

Publishing sends `inertiaui.announcement.published` on the private `inertiaui.announcements` channel. The PHP provider registers the private channel for signed-in users. In Rust, the channel callback uses the `Authenticated<User>` extractor for the same check. On Laravel Go, the package registers the channel for signed-in users while `cfg.BroadcastAnnouncements` is on. The event carries the ID and optional context. Each browser fetches the content through its own authorized inbox endpoint.

The announcement plays the [sound](notification-center-browser-alerts.md#sound) and shows the [desktop notification](notification-center-browser-alerts.md#desktop-notifications) that you enabled, unless it arrives outside the user's [notification hours](preferences-notification-hours.md) or while the user [paused their notifications](preferences-pausing.md). It also runs your [arrival callback](notification-center-real-time-updates.md#running-code-on-arrival).

> [!INFO] Queued broadcasts
> PHP queues the `ShouldBroadcast` event after the publishing transaction commits. The Rust adapter hands the committed announcement to Laravel's broadcast connection from a background task. Laravel Go queues the broadcast on the application's queue, after any open database transaction commits.

## Reading Announcements on the Server

Read the announcement through the recipient’s inbox so the request applies the current audience, preferences, context and individual read state. A read, archive, snooze or dismissal affects only that recipient.

**Laravel PHP**

```php
use InertiaUI\Notifications\Inbox;
use InertiaUI\Notifications\Models\InboxAnnouncement;

$announcement = InboxAnnouncement::inboxQuery($user, Inbox::context())
    ->latest()
    ->first();

$announcement->markAsRead();
```

**Laravel Rust**

```rust
use inertiaui_notifications::inbox::Mutation;

let scope = center.scope(&recipient).await?;
center.inbox.mutate(&scope, &announcement_id, Mutation::Read).await?;
```

```go
// Laravel Go
announcement, err := notifications.Find(r, &user, announcementID)
if err != nil {
	return web.Fail(err)
}

if err := announcement.MarkAsRead(r); err != nil {
	return web.Fail(err)
}

return web.Back()
```

The inbox summary includes visible announcements. PHP's `inbox` relation and Rust's `find_personal` return personal notifications. On Laravel Go, `notifications.Find` returns announcements as well. Deleting a PHP announcement model removes it for every user. Dismissing an item through the inbox of any backend only affects the current recipient.

> [!WARNING] UUID and ULID keys
> Laravel Rust and Laravel Go store recipient and context keys as strings. PHP notifiable models with UUID or ULID keys need a change to the `inbox_announcement_states` table of the published announcements migration too, as the [notification center setup](notification-center-setup.md#run-the-migration) describes.
