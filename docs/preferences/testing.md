---
title: Testing Preferences
description: Test preferences, digest delivery, notification hours, and pauses using PHP assertions, the Rust store and a test transport, or the Laravel Go test client.
---

# Testing Preferences

To test a category choice, turn off its mail channel for one recipient. Verify that delivery is disabled for that category and still enabled for another. Use the same configured categories and authenticated recipient throughout the test.

::: code-group

```php [Laravel PHP]
use App\Models\User;

it('turns off billing emails', function () {
    $user = User::factory()->create();

    $this->actingAs($user)
        ->postJson('/_inertia-notifications/preferences', ['preferences' => ['billing' => ['mail' => false]]])
        ->assertOk();

    $this->assertPreferenceSet($user, 'billing', 'mail', enabled: false);
    $this->assertPreferenceSet($user, 'comments', 'mail', enabled: true);
});
```

```rust [Laravel Rust]
use laravel::testing::MakesHttpRequests;
use serde_json::json;

app.post("/_inertia-notifications/preferences")
    .acting_as(&user)
    .json(json!({"preferences": {"billing": {"mail": false}}}))
    .await
    .assert_ok();

let saved = center.preferences_for(&recipient).get().await?;
assert!(!saved.allows("billing", "mail"));
assert!(saved.allows("comments", "mail"));
```

```go [Laravel Go]
package feature_test

import (
	"testing"

	notifications "github.com/inertiaui/notifications/go"

	"app/database/factories"
	"app/tests"
)

func TestTurningOffBillingEmails(t *testing.T) {
	client := tests.New(t)
	user := client.Create(factories.User)

	client.ActingAs(&user).
		PostJSON("/_inertia-notifications/preferences", map[string]any{
			"preferences": map[string]any{"billing": map[string]bool{"mail": false}},
		}).
		AssertOK()

	prefs, err := notifications.PreferencesOf(client.Context(), &user)
	if err != nil {
		t.Fatal(err)
	}
	if prefs.Allows("billing", "mail") {
		t.Error("billing emails are still on")
	}
	if !prefs.Allows("comments", "mail") {
		t.Error("comment emails are off")
	}
}
```

:::

Use the application’s normal preference configuration in the test. The Rust service provider registers the package migrations, so `refresh_database` creates the tables in each test's database. Resolve the registered `NotificationCenter` from the application and use the same recipient as the test user’s inbox route. In Laravel Go, the package registers its migrations too, so the `laraveltest.RefreshDatabase` option of your `tests.New` creates the tables, and `notifications.PreferencesOf` reads the saved preferences with `client.Context()`. PHP’s `InteractsWithNotificationCenter` trait adds the preference assertions to a Pest or PHPUnit test. [Notification center test setup](/notification-center/testing)

PHP’s `assertPreferenceSet` requires a configured category and a channel it offers. Use a configured key in the assertion when testing the Rust store or `notifications.PreferencesOf` directly. Unknown categories allow delivery by design.

To test a global channel switch, turn off mail and check the global state as well as a category that offers mail. [Turning off a channel](/preferences/categories#turning-off-a-channel)

::: code-group

```php [Laravel PHP]
use App\Models\User;

it('turns off every email', function () {
    $user = User::factory()->create();

    $this->actingAs($user)
        ->postJson('/_inertia-notifications/preferences', ['channels' => ['mail' => false]])
        ->assertOk();

    $this->assertChannelPreferenceSet($user, 'mail', enabled: false);
    $this->assertPreferenceSet($user, 'billing', 'mail', enabled: false);
});
```

```rust [Laravel Rust]
use laravel::testing::MakesHttpRequests;
use serde_json::json;

app.post("/_inertia-notifications/preferences")
    .acting_as(&user)
    .json(json!({"channels": {"mail": false}}))
    .await
    .assert_ok();

let saved = center.preferences_for(&recipient).get().await?;
assert!(!saved.channel_enabled("mail"));
assert!(!saved.allows("billing", "mail"));
```

```go [Laravel Go]
# package feature_test
#
# import (
# 	"testing"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/laraveltest"
#
# 	"app/models"
# )
#
# func _(t *testing.T, client *laraveltest.Client, user models.User) {
client.ActingAs(&user).
	PostJSON("/_inertia-notifications/preferences", map[string]any{
		"channels": map[string]bool{"mail": false},
	}).
	AssertOK()

prefs, err := notifications.PreferencesOf(client.Context(), &user)
if err != nil {
	t.Fatal(err)
}
if prefs.ChannelEnabled("mail") {
	t.Error("email is still on")
}
if prefs.Allows("billing", "mail") {
	t.Error("billing emails are still on")
}
# }
```

:::

## Digests and Notification Hours

To test a digest, select a frequency, route the notification and check the result after its due time. A Rust test can run the worker with a future timestamp and inspect the batch in the sender callback. In a PHP test, fake the final notification after the package has held the original delivery. A Laravel Go test travels past the digest time, runs the `inertia-notifications:send-digests` command, and asserts the `notifications.Digest` notification with `notificationtest`.

::: code-group

```php [Laravel PHP]
use App\Models\User;
use App\Notifications\CommentPosted;
use Illuminate\Support\Facades\Notification;
use InertiaUI\Notifications\NotificationPreferences;

it('sends the comments of the day in one digest', function () {
    $user = User::factory()->create();

    NotificationPreferences::update($user, frequencies: ['comments' => 'daily']);

    $user->notify(new CommentPosted);

    $this->assertInboxMessage($user, 'Sophie commented on your post');
    $this->assertHeldForDigest($user, 'Sophie commented on your post');

    Notification::fake();

    $this->travel(1)->day();
    $this->artisan('inertia-notifications:send-digests');

    $this->assertDigestSent($user, 'Sophie commented on your post');
    $this->assertNothingHeldForDigest($user);
});
```

```rust [Laravel Rust]
use inertiaui_notifications::digest::DeliveryDecision;
use inertiaui_notifications::preferences::{Frequency, PreferenceUpdate};
use inertiaui_notifications::{InboxDelivery, InboxMessage};
use jiff::{SignedDuration, Timestamp};

let update = PreferenceUpdate {
    frequencies: [("comments".into(), Frequency::Daily)].into(), ..Default::default()
};
center.preferences_for(&recipient).update(update).await?;

let delivery = InboxDelivery::new(
    "CommentPosted",
    InboxMessage::new("Sophie commented on your post").category("comments"),
);
let stored = center.deliver(&recipient, &delivery.id, &delivery.kind, &delivery.message).await?;
assert!(stored.is_some());
let decision = center.delivery_decision(
    &recipient, &delivery.id, &delivery.kind, &delivery.message, "mail", true,
).await?;
assert_eq!(decision, DeliveryDecision::Held);

let due = Timestamp::now().checked_add(SignedDuration::from_hours(48))?;
let config = &center.config.preferences;
let report = center.digests.send_due(config, &center.inbox, due, |batch| async move {
    assert_eq!(batch.channel, "mail");
    assert_eq!(batch.items[0].data["title"], "Sophie commented on your post");
    Ok(())
}).await?;
assert_eq!(report.recipients_sent, 1);
assert!(report.failures.is_empty());

let retry = center.digests.send_due(config, &center.inbox, due, |_| async {
    panic!("The digest was already sent");
}).await?;
assert_eq!(retry.recipients_sent, 0);
```

```go [Laravel Go]
package feature_test

import (
	"testing"
	"time"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
	"go.laravel.com/notification"
	"go.laravel.com/notificationtest"
	"go.laravel.com/str"

	"app/database/factories"
	"app/models"
	appnotifications "app/notifications"
	"app/tests"
)

func TestTheCommentsOfTheDayGoOutInOneDigest(t *testing.T) {
	client := tests.New(t)
	ctx := client.Context()
	user := client.Create(factories.User)

	_, err := notifications.UpdatePreferences(ctx, &user, notifications.PreferenceChange{
		Frequencies: map[string]notifications.Frequency{"comments": notifications.Daily},
	})
	if err != nil {
		t.Fatal(err)
	}

	comment := appnotifications.CommentPosted{ID: str.UUID()}
	if err := notification.Send(ctx, comment, &user); err != nil {
		t.Fatal(err)
	}
	decision, err := notifications.Decide(ctx, &user, comment.Message(), "mail")
	if err != nil {
		t.Fatal(err)
	}
	if decision != notifications.DecisionHeld {
		t.Errorf("the mail is %q, want held", decision)
	}

	notificationstest.AssertInboxMessage(t, ctx, &user, "Sophie commented on your post")
	notificationstest.AssertHeldForDigest(t, ctx, &user, "Sophie commented on your post")

	sent := notificationtest.New(client)

	client.Travel(24 * time.Hour)
	client.Command("inertia-notifications:send-digests").AssertSuccessful()

	sent.AssertSentTo(&user, notificationstest.DigestWith[models.User]("Sophie commented on your post"))
	notificationstest.AssertNothingHeldForDigest(t, ctx, &user)
}
```

:::

| What to verify | Laravel PHP | Laravel Rust | Laravel Go |
| --- | --- | --- | --- |
| Category frequency | `assertDigestFrequency($notifiable, $category, $frequency)` | Compare `saved.frequency(category)` with a `Frequency` value. | Compare `prefs.Frequency(category)` with a `notifications.Frequency` value. |
| A delivery was held | `assertHeldForDigest($notifiable, $callback, $times)` | Check for `DeliveryDecision::Held` from the external channel decision. | `notificationstest.AssertHeldForDigest(t, ctx, &user, title)`, or check for `notifications.DecisionHeld`. |
| No matching deliveries remain | `assertNothingHeldForDigest($notifiable)` | Run `send_due` past all expected due times in an isolated test database and check that the sender receives no batches. | `notificationstest.AssertNothingHeldForDigest(t, ctx, &user)`, `notificationstest.AssertNotHeldForDigest(t, ctx, &user, title)` |
| Digest content and count | `assertDigestSent($notifiable, $callback)`, `assertNoDigestSent($notifiable)` | Inspect the sender callback’s `DigestBatch` and the returned report’s `recipients_sent` and `failures`. | `sent.AssertSentTo(&user, notificationstest.DigestWith[models.User](title))` with a `notificationtest` fake, or `mails.Sent[notifications.DigestMail]()` with a `mailtest` fake. |
| Inside or outside the schedule | `assertWithinNotificationHours($notifiable)`, `assertOutsideNotificationHours($notifiable)` | Read a snapshot with `prefs.at(instant).get().await?` and check `saved.within_notification_hours()`. | Check `prefs.WithinNotificationHours(at)`. |
| Paused until a time, resumed, or expired | `assertNotificationsPaused($notifiable, $until)`, `assertNotificationsNotPaused($notifiable)` | Compare `saved.paused_until()` on a snapshot at the test instant with `Some(until)` or `None`. | Compare `prefs.PausedUntil()` with the end time, or nil. |

On Laravel Go, read the frequencies, the schedule and the pause from `notifications.PreferencesOf(client.Context(), &user)`. Its `WithinNotificationHours` method takes the time to check, and `PausedUntil` returns the end of the pause, or nil.

For PHP assertions, a digest matcher can be a title or a callback. Held-message callbacks also receive the scheduled time in `sendAt` and channel names in `channels`. The PHP pause and notification-hours assertions require the corresponding feature to be enabled. On Laravel Go, `notificationstest.Held` returns the held notifications with the same `sendAt` and `channels` keys for your own checks.

`Notification::fake` keeps every channel from running, also the one that holds the notification, so send the notification before you fake. The `assertDigestSent` and `assertNoDigestSent` methods need the fake. On Laravel Go, the fake that `notificationtest.New` installs keeps the inbox channel from running too, so install it after you send the notification, as the example above does.

A notification-hours check covers the schedule alone. Check the recipient’s pause separately when testing whether delivery should wait. [Testing a pause](/preferences/pausing#testing)
