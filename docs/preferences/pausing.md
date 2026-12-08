---
title: Pausing Notifications
description: Let users pause their notifications until a time they choose, such as for an hour or until tomorrow, while the notification center still shows each notification right away.
---

# Pausing Notifications

Pausing lets users silence their notifications for a while, such as for an hour during a meeting or until tomorrow morning. Enable pausing in the [preferences configuration](/preferences/setup#list-the-categories) to offer it in the notification center.

::: code-group

```php [Laravel PHP]
// config/inertia-notifications.php

return [
    'pause' => [
        'enabled' => true,
    ],
];
```

```rust [Laravel Rust]
preferences.pause_enabled = true;
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _(cfg *notifications.Config) {
cfg.Preferences.Pause.Enabled = true
# }
```

:::

The **More actions** menu in the notification center offers **For 30 minutes**, **For 1 hour**, **For 2 hours**, and **Until tomorrow**. During a pause the bell shows the paused state, and the panel shows its end time and a **Resume** button. Customize the menu with `pause.presets` in PHP or `center.config.preferences.pause_presets` in Rust. In Go, set `cfg.Preferences.Pause.Presets`. [Pause controls](/notification-center/component#pausing-notifications)

A pause works with or without notification hours. Configure digest delivery so queued email can go out when the pause ends. [Digest setup](/preferences/digests#setup)

## What Waits During a Pause

While a user's notifications are paused, notifications reach them as they do [outside their notification hours](/preferences/notification-hours#what-waits-outside-notification-hours). The notification center stores each notification right away without a toast, sound, desktop notification, or push, and the channels that digests hold, such as `mail`, wait until the pause ends. A digest whose time falls within the pause waits as well. On Laravel Go, `notifications.Decide` returns `notifications.DecisionHeld` for those channels.

Locked categories, and notifications without a category in the configuration, send as usual. A notification that arrives during a pause has a `quiet` key of `true`, like one that arrives outside the notification hours.

## Pauses and Notification Hours

The emails that wait during a pause are sent once the pause has ended and the notification hours have started. For example, a user whose notification hours end at 17:00 and who pauses until 18:00 receives the held emails when the next notification hours start, such as at 09:00 the next day. A pause that ends within the notification hours sends them at the end of the pause.

## Resuming

Resuming early makes emails held by the pause eligible for the next digest run. A digest already due can go out on that run. Other items keep their original delivery times. If notification hours are also enabled, delivery waits until those hours begin.

A pause stops on its own once its time has come, so the package treats a pause that has passed as no pause at all.

<a id="pausing-in-php"></a>

## Pausing from the Backend

Pause one recipient until a future time, or for a duration such as two hours. In Rust, use `pause_until(until)` when the end time is already known. In Go, `notifications.Pause` takes the end time. Resume the recipient explicitly to allow delivery sooner.

::: code-group

```php [Laravel PHP]
use App\Models\User;
use InertiaUI\Notifications\DoNotDisturb;
use InertiaUI\Notifications\NotificationPreferences;

$user = User::find(1);

NotificationPreferences::pause($user, now()->addHours(2));
NotificationPreferences::pausedUntil($user); // the end of the pause, or null
DoNotDisturb::active($user); // true while paused or outside the notification hours
NotificationPreferences::resume($user);
```

```rust [Laravel Rust]
use jiff::SignedDuration;

let prefs = center.preferences_for(&recipient);
let saved = prefs.pause_for(SignedDuration::from_hours(2)).await?;
let until = saved.paused_until();
prefs.resume().await?;
```

```go [Laravel Go]
# import (
# 	"time"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/date"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, user models.User) *web.Response {
err := notifications.Pause(r, &user, date.Now(r).Add(2*time.Hour))
if err != nil {
	return web.Fail(err)
}

prefs, err := notifications.PreferencesOf(r, &user)
if err != nil {
	return web.Fail(err)
}
until := prefs.PausedUntil() // the end of the pause, or nil

if err := notifications.Resume(r, &user); err != nil {
	return web.Fail(err)
}
# 	_ = until
#
# 	return web.Back()
# }
```

:::

A past end time raises `InvalidArgumentException` in PHP or returns `PreferenceError::Invalid` in Rust. A programmatically saved pause takes effect while the application offers pausing. In Go, `notifications.Pause` returns an error for an end time that isn't in the future. Go's `notifications.Pause` and `notifications.Resume` also return an error while the application doesn't offer pausing.

### Listening for Pauses

To reflect a pause elsewhere, listen for a change to the recipient’s pause or an early resumption. Register the PHP listener or attach the Rust callback to the preference store before booting the service provider. In Laravel Go, listen for `notifications.Paused` and `notifications.Resumed` with your user model as the type argument, and register the listeners with `laravel.Listen` in `listeners.All`.

::: code-group

```php [Laravel PHP]
namespace App\Listeners;

use App\Services\TeamChat;
use InertiaUI\Notifications\Events\NotificationsPaused;

class ShowPausedStatus
{
    public function __construct(protected TeamChat $chat) {}

    public function handle(NotificationsPaused $event): void
    {
        $this->chat->setStatus($event->notifiable, "Notifications paused until {$event->until->format('H:i')}");
    }
}
```

```rust [Laravel Rust]
# let chat = Chat;
use inertiaui_notifications::preferences::PreferenceEvent;

center.preferences = center.preferences.clone().with_events(move |event| match event {
    PreferenceEvent::Paused { owner, until } => chat.set_paused_until(&owner, Some(until)),
    PreferenceEvent::Resumed { owner } => chat.set_paused_until(&owner, None),
    PreferenceEvent::Changed { .. } => {}
});
```

```go [Laravel Go]
# package listeners
#
# import (
# 	"context"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	laravel "go.laravel.com"
#
# 	"app/models"
# )
#
# var chat interface {
# 	SetStatus(ctx context.Context, user *models.User, status string) error
# }
#
func ShowPausedStatus(ctx context.Context, e notifications.Paused[models.User]) error {
	return chat.SetStatus(ctx, e.User, "Notifications paused until "+e.Until.Format("15:04"))
}

func ClearPausedStatus(ctx context.Context, e notifications.Resumed[models.User]) error {
	return chat.SetStatus(ctx, e.User, "")
}

var All = []laravel.Listener{
	laravel.Listen(ShowPausedStatus),
	laravel.Listen(ClearPausedStatus),
}
```

:::

The `chat` object in the Rust callback and the Go listeners is your application’s team chat integration. A pause event identifies the recipient and carries the new end time. A resumption identifies the recipient whose active pause ended early. PHP exposes the recipient as `notifiable`. Rust supplies its owner key. Go's events hold the user model in their `User` field. Handlers run after the change commits. Resuming an expired pause produces no event.

## JSON Endpoints

The pause endpoints use the notification center’s prefix and authentication. Each returns `404` while pausing is disabled. PHP route names are `inertia-notifications.pause` and `inertia-notifications.resume`. [Notification center endpoints](/notification-center/custom-interfaces#json-endpoints)

| Method | Path | Description |
| --- | --- | --- |
| `POST` | `/pause` | Pauses the notifications until the `until` time, such as `{ "until": "2026-11-18T15:00:00Z" }`. The time must be in the future. |
| `POST` | `/resume` | Resumes the notifications. |

Both routes respond with the new `counts` and a `change` that holds the end of the pause, or `null` once the user resumed:

```json
{
    "counts": {
        "unread": 3,
        "unseen": 1,
        "categories": { "billing": 2, "comments": 1 },
        "latest": "2026-11-18T13:52:00+00:00",
        "latestIds": ["9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47"],
        "revision": 1794938400000000
    },
    "change": { "kind": "pause", "until": "2026-11-18T15:00:00+00:00" }
}
```

With [changes in other sessions](/notification-center/real-time-updates#changes-in-other-sessions) turned on, the user's other browsers and devices receive the same change. The [shared prop](/notification-center/configuration#the-shared-prop) holds the pause of the signed-in user under its `pause` key.

## Testing

To test a pause, enable pausing, set a future end time and check that a mail delivery is held. Resume the recipient and verify that the active pause is cleared.

::: code-group

```php [Laravel PHP]
use App\Models\User;
use App\Notifications\CommentPosted;

it('holds the comment emails while the user is paused', function () {
    $this->freezeTime();
    $user = User::factory()->create();

    $this->actingAs($user)
        ->postJson('/_inertia-notifications/pause', ['until' => now()->addHour()->toIso8601String()])
        ->assertOk();

    $this->assertNotificationsPaused($user, now()->addHour());

    $user->notify(new CommentPosted);

    $this->assertHeldForDigest($user, 'Sophie commented on your post');

    $this->postJson('/_inertia-notifications/resume')->assertOk();

    $this->assertNotificationsNotPaused($user);
});
```

```rust [Laravel Rust]
# let id = String::new();
use inertiaui_notifications::{InboxMessage, digest::DeliveryDecision};
use jiff::{SignedDuration, Timestamp};

let now = Timestamp::now();
let prefs = center.preferences_for(&recipient).at(now);
let until = now.checked_add(SignedDuration::from_hours(1))?;
let paused = prefs.pause_until(until).await?;
assert_eq!(paused.paused_until(), Some(until));

let message = InboxMessage::new("Sophie commented on your post").category("comments");
let stored = center.deliver(&recipient, &id, "CommentPosted", &message).await?.is_some();
let decision = center.delivery_decision(&recipient, &id, "CommentPosted", &message, "mail", stored).await?;
assert_eq!(decision, DeliveryDecision::Held);
assert!(prefs.resume().await?.paused_until().is_none());
```

```go [Laravel Go]
package feature_test

import (
	"testing"
	"time"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
	"go.laravel.com/date"
	"go.laravel.com/notification"
	"go.laravel.com/str"

	"app/database/factories"
	appnotifications "app/notifications"
	"app/tests"
)

func TestCommentEmailsWaitWhileTheUserIsPaused(t *testing.T) {
	client := tests.New(t)
	ctx := client.Context()
	user := client.Create(factories.User)
	until := date.Now(ctx).Add(time.Hour).Truncate(time.Second)

	client.ActingAs(&user).
		PostJSON("/_inertia-notifications/pause", map[string]any{"until": until.Format(time.RFC3339)}).
		AssertOK()

	comment := appnotifications.CommentPosted{ID: str.UUID()}
	if err := notification.Send(ctx, comment, &user); err != nil {
		t.Fatal(err)
	}

	// The comment's mail job decides with the same message.
	decision, err := notifications.Decide(ctx, &user, comment.Message(), "mail")
	if err != nil {
		t.Fatal(err)
	}
	if decision != notifications.DecisionHeld {
		t.Errorf("the mail is %q, want held", decision)
	}
	notificationstest.AssertHeldForDigest(t, ctx, &user, "Sophie commented on your post")

	client.ActingAs(&user).PostJSON("/_inertia-notifications/resume", nil).AssertOK()

	prefs, err := notifications.PreferencesOf(ctx, &user)
	if err != nil {
		t.Fatal(err)
	}
	if prefs.PausedUntil() != nil {
		t.Errorf("the user is still paused until %v", prefs.PausedUntil())
	}
}
```

:::

PHP’s `assertNotificationsPaused` accepts the expected end time as a second argument. In Rust, `at(now)` fixes the time used by the scoped preference operations and their snapshots. In Go, `notifications.PreferencesOf` returns the end of the pause from its `PausedUntil` method. [Testing preferences](/preferences/testing#digests-and-notification-hours)
