---
title: Backend Preferences API
description: Read and save the preferences, digest frequencies, notification hours, and pause of a user in Laravel PHP, Rust or Go, and handle preference changes after commit.
---

# Backend Preferences API

Read a recipient’s choices before sending a notification or update those choices from your application. In Laravel PHP, pass the user model to `NotificationPreferences`. In Laravel Rust, resolve the notification center or accept it in a handler as `Inject<NotificationCenter>`. Its `preferences_for` handle can read and update the same recipient’s settings. In Laravel Go, pass the user model to `notifications.PreferencesOf` and `notifications.UpdatePreferences`.

::: code-group

```php [Laravel PHP]
use App\Models\User;
use InertiaUI\Notifications\NotificationPreferences;

$user = User::find(1);

NotificationPreferences::enabled($user, 'billing', 'mail'); // false when the user turned it off
NotificationPreferences::enabled($user, 'product', 'mail'); // false until the user turns it on
NotificationPreferences::channelEnabled($user, 'mail'); // false when the user turned off email for every category

NotificationPreferences::update($user, ['billing' => ['mail' => false]]);
NotificationPreferences::update($user, channels: ['mail' => false]);

NotificationPreferences::for($user); // the preferences as the component reads them
```

```rust [Laravel Rust]
use inertiaui_notifications::{NotificationCenter, preferences::PreferenceUpdate};

let center = laravel::resolve::<NotificationCenter>().await?;
let prefs = center.preferences_for(&recipient);
let current = prefs.get().await?;
let billing_email = current.allows("billing", "mail");
let product_email = current.allows("product", "mail");
let email_enabled = current.channel_enabled("mail");

let changes = PreferenceUpdate::default()
    .category_channel("billing", "mail", false)
    .global_channel("mail", false);
let saved = prefs.update(changes).await?;
let listing = saved.listing();
```

```go [Laravel Go]
package settings

import (
	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/web"

	"app/models"
)

func UpdateEmail(r *web.Request) *web.Response {
	user := r.User[models.User]()

	prefs, err := notifications.PreferencesOf(r, user)
	if err != nil {
		return web.Fail(err)
	}
	billingEmail := prefs.Allows("billing", "mail") // false when the user turned it off
	productEmail := prefs.Allows("product", "mail") // false until the user turns it on
	emailEnabled := prefs.ChannelEnabled("mail")    // false when the user turned off email for every category

	_, err = notifications.UpdatePreferences(r, user, notifications.PreferenceChange{
		Categories: map[string]map[string]bool{"billing": {"mail": false}},
		Channels:   map[string]bool{"mail": false},
	})
	if err != nil {
		return web.Fail(err)
	}
# 	_, _, _ = billingEmail, productEmail, emailEnabled

	return web.Back()
}
```

:::

For an individual delivery, check the category together with the channel. PHP’s `enabled` takes the configured preference channel key. Rust’s `allows` takes the delivery channel name, such as `mail` or `broadcast`. Go's `Allows` takes the preference channel key, like PHP's `enabled`. Each respects global switches and locked categories. To read the global switch alone, pass the preference channel key to `channelEnabled`, `channel_enabled` or `ChannelEnabled`. An unlisted channel or a channel without a global switch is always on.

To display the user’s switches, use `NotificationPreferences::for($user)` or `prefs.get().await?.listing()`. Both return the translated payload read by the settings component. A Rust update returns the committed snapshot so you can also use its listing immediately. On Laravel Go, the [preferences endpoint](/preferences/custom-forms#json-endpoints) returns this payload, and `notifications.UpdatePreferences` returns the saved `UserPreferences`.

Updates apply to editable choices offered by the configuration and visible to the recipient. [Filtering Categories per User](/preferences/categories#filtering-categories-per-user) also filters the built-in endpoints and ignores updates to hidden categories without deleting their saved choices. Locked categories and channels without a [global switch](/preferences/categories#turning-off-a-channel) keep their configured behavior.

## Frequencies and Notification Hours

Use the same recipient preferences to read frequencies and notification hours or change the end of a pause. In Rust, the scoped preferences use the current time. Use `center.preferences_for(&recipient).at(instant)` to evaluate settings at a fixed instant in a test. In Go, `WithinNotificationHours` takes the time to check, and `PausedUntil` compares with the application's clock, which a test moves with the client's `Travel` or `TravelTo` method.

::: code-group

```php [Laravel PHP]
use App\Models\User;
use InertiaUI\Notifications\Digest;
use InertiaUI\Notifications\DoNotDisturb;
use InertiaUI\Notifications\NotificationHours;
use InertiaUI\Notifications\NotificationHoursChange;
use InertiaUI\Notifications\NotificationPreferences;

$user = User::find(1);

NotificationPreferences::frequency($user, 'comments'); // 'instant', 'hourly', 'daily', or 'weekly'
NotificationPreferences::offeredFrequencies(); // ['instant', 'hourly', 'daily', 'weekly']
NotificationPreferences::timezone($user); // the timezone that the digests of the user are sent in
NotificationPreferences::notificationHours($user)->days; // ['monday' => ['07:00-22:00'], ...]
NotificationPreferences::pausedUntil($user); // the end of the user's pause, or null
NotificationHours::within($user); // false outside the notification hours
NotificationHours::next($user, now()); // the start of the next notification hours, or now within them
DoNotDisturb::active($user); // true while notifications arrive silently, outside the hours or during a pause
DoNotDisturb::endsAt($user, now()); // the time when notifications reach the user again, or now

NotificationPreferences::update($user, frequencies: ['comments' => 'daily'], timezone: 'Europe/Amsterdam');
NotificationPreferences::update($user, notificationHours: new NotificationHoursChange(
    enabled: true,
    days: ['saturday' => [], 'sunday' => ['10:00-18:00']],
));
NotificationPreferences::pause($user, now()->addHour());
NotificationPreferences::resume($user);

Digest::query($user)->get(); // the held notifications of the user
```

```rust [Laravel Rust]
use inertiaui_notifications::preferences::{Frequency, HoursUpdate, PreferenceUpdate};
use jiff::SignedDuration;

let prefs = center.preferences_for(&recipient);
let update = PreferenceUpdate {
    frequencies: [("comments".into(), Frequency::Daily)].into(),
    timezone: Some("Europe/Amsterdam".into()),
    notification_hours: Some(HoursUpdate {
        enabled: Some(true),
        days: [("saturday".into(), vec![]), ("sunday".into(), vec!["10:00-18:00".into()])].into(),
    }),
    ..Default::default()
};
let saved = prefs.update(update).await?;
let frequency = saved.frequency("comments");
let zone = saved.timezone();
let hours = saved.notification_hours();
let within_hours = saved.within_notification_hours();
let next_delivery = saved.next_delivery()?; // Includes an active pause.

prefs.pause_for(SignedDuration::from_hours(1)).await?;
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
prefs, err := notifications.UpdatePreferences(r, &user, notifications.PreferenceChange{
	Frequencies: map[string]notifications.Frequency{"comments": notifications.Daily},
	Timezone:    "Europe/Amsterdam",
	NotificationHours: &notifications.HoursChange{
		Enabled: new(true),
		Days:    map[string][]string{"saturday": {}, "sunday": {"10:00-18:00"}},
	},
})
if err != nil {
	return web.Fail(err)
}
frequency := prefs.Frequency("comments")
zone := prefs.Timezone()
hours := prefs.NotificationHours()
withinHours := prefs.WithinNotificationHours(date.Now(r))
pausedUntil := prefs.PausedUntil() // the end of the user's pause, or nil

if err := notifications.Pause(r, &user, date.Now(r).Add(time.Hour)); err != nil {
	return web.Fail(err)
}
if err := notifications.Resume(r, &user); err != nil {
	return web.Fail(err)
}
# 	_, _, _, _, _ = frequency, zone, hours, withinHours, pausedUntil
#
# 	return web.Back()
# }
```

:::

Updating hours replaces only the weekdays you include. A valid schedule needs a range on at least one day and a timezone the backend recognizes. PHP throws `InvalidArgumentException` and Rust returns `PreferenceError::Invalid` for invalid schedules. An unoffered frequency in a programmatic update is ignored in PHP and returns `PreferenceError::Invalid` in Rust. Go's `notifications.UpdatePreferences` returns an error for both. [Choosing frequencies](/preferences/digests#choosing-the-frequencies)

## Listening for Changes

Keep another service, such as an email provider, in sync by listening for committed preference changes. Edits from the component, a custom form or a programmatic update use the same event path.

::: code-group

```php [Laravel PHP]
namespace App\Listeners;

use App\Services\Newsletter;
use InertiaUI\Notifications\Events\NotificationPreferencesChanged;

class SyncNewsletterSubscription
{
    public function __construct(protected Newsletter $newsletter) {}

    public function handle(NotificationPreferencesChanged $event): void
    {
        $subscribed = $event->categories['product']['mail'] ?? null;

        if ($subscribed !== null) {
            $this->newsletter->update($event->notifiable, subscribed: $subscribed);
        }
    }
}
```

```rust [Laravel Rust]
# let newsletter = Newsletter;
use inertiaui_notifications::preferences::PreferenceEvent;

center.preferences = center.preferences.clone().with_events(move |event| {
    if let PreferenceEvent::Changed { owner, categories, .. } = event
        && let Some(subscribed) = categories.get("product").and_then(|c| c.get("mail"))
    {
        newsletter.set_subscribed(&owner, *subscribed);
    }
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
# var newsletter interface {
# 	Update(ctx context.Context, user *models.User, subscribed bool) error
# }
#
func SyncNewsletterSubscription(ctx context.Context, e notifications.PreferencesChanged[models.User]) error {
	subscribed, changed := e.Categories["product"]["mail"]
	if !changed {
		return nil
	}

	return newsletter.Update(ctx, e.User, subscribed)
}

var All = []laravel.Listener{
	laravel.Listen(SyncNewsletterSubscription),
}
```

:::

In the Rust callback and the Go listener, `newsletter` is your application’s newsletter integration. Attach the callback to the center before registering it with `Notifications::new(center)`. In Laravel Go, register the listener with `laravel.Listen` in your application's `listeners.All`. The PHP listener receives a `NotificationPreferencesChanged` event and the Rust callback receives `PreferenceEvent::Changed`. The Go listener receives a `notifications.PreferencesChanged` event with your user model as its type argument.

| Changed setting | Laravel PHP | Laravel Rust | Laravel Go |
| --- | --- | --- | --- |
| Recipient | `notifiable` model | `owner` key | `User` model |
| Choices by category and channel | `categories` | `categories` | `Categories` |
| Global channel switches | `channels` | `channels` | `Channels` |
| Digest frequencies by category | `frequencies` | `frequencies` | `Frequencies` |
| New notification hours, when changed | `notificationHours` | `hours` | `NotificationHours` |

Each value is the new choice. The event leaves out choices that stayed the same, and the package does not dispatch it when nothing changed, such as for a change of the timezone alone. PHP defers the event until the surrounding database transaction commits. Rust invokes the callback after the preference store commits its update. Laravel Go dispatches the event after the change commits, and its listeners also wait for a surrounding database transaction to commit.

Pausing and resuming produce their own events. [Listening for pauses](/preferences/pausing#listening-for-pauses)
