---
title: Reading and Changing Notifications
description: Read, count, and change a user’s stored notifications. Keep the results of actions, update or retract sent notifications, and import past ones.
---

# Reading and Changing Notifications

Read a recipient’s inbox summary to get its unread and unseen counts. Both include visible announcements and exclude archived and snoozed items. In Laravel Rust, pass a user that implements `Receives<Inbox>`. Its route supplies the active context and audiences. In Laravel Go, pass the user to `notifications.CountsOf`, and the user's `InboxRoute` method supplies them.

::: code-group

```php [Laravel PHP]
$user = User::find(1);

$user->inbox()->unread()->count();

$counts = $user->inboxCounts();

$counts->unread; // 3
$counts->unseen; // 1
```

```rust [Laravel Rust]
use inertiaui_notifications::Inbox;

let counts = Inbox::counts(&user).await?;
let unread = counts.unread;
let unseen = counts.unseen;
```

```go [Laravel Go]
package dashboard

import (
	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/auth"
	"go.laravel.com/inertia"
	"go.laravel.com/web"

	"app/models"
)

func Show(r *web.Request) *web.Response {
	counts, err := notifications.CountsOf(r, auth.User[models.User](r))
	if err != nil {
		return web.Fail(err)
	}

	return inertia.Render("Dashboard", inertia.Props{
		"unread": counts.Unread, // 3
		"unseen": counts.Unseen, // 1
	})
}
```

:::

If you already have a Rust `NotificationCenter` and a `Recipient`, use `center.counts_for(&recipient).await?` for the same counts.

Filter the notifications according to the state you want to inspect. PHP exposes model query scopes. In Rust, pass the built-in filter name in `ListOptions` or inspect the timestamps of a returned item. In Laravel Go, inspect the timestamps of the notification that `notifications.Find` returns.

| State | Laravel PHP | Laravel Rust | Laravel Go |
| --- | --- | --- | --- |
| Active | `active()` | `"all"` filter | `ArchivedAt` is nil, and `SnoozedUntil` is nil or past |
| Unread or read | `unread()`, `read()` | `"unread"` for active unread items, `readAt` for an individual item | Inspect `ReadAt` |
| Unseen | `unseen()` | Inspect `seenAt` | Inspect `SeenAt` |
| Snoozed until a future time | `snoozed()` | `"snoozed"` filter | Inspect `SnoozedUntil` |
| Archived | `archived()` | `"archived"` filter | Inspect `ArchivedAt` |

Mark an item as read, snooze it until a given time, or save the result of an action. Scope the operation to the recipient whose state you intend to change. In Laravel Go, `notifications.Find` returns the user's notification, and its methods change it for that user. A notification that another user owns, or that doesn't exist, gives an error that `web.Fail` answers with a 404.

::: code-group

```php [Laravel PHP]
use InertiaUI\Notifications\Models\InboxNotification;

$notification = InboxNotification::first();

$notification->markAsRead();   // also marks it as seen
$notification->markAsUnread();
$notification->markAsSeen();
$notification->archive();
$notification->unarchive();
$notification->snooze(now()->addDay());
$notification->unsnooze();
$notification->isRead();
$notification->complete('Approved');
$notification->revertResult();
$notification->isCompleted();
```

```rust [Laravel Rust]
# let id = String::new();
use inertiaui_notifications::inbox::Mutation;

let scope = center.scope(&recipient).await?;
center.inbox.mutate(&scope, &id, Mutation::Read).await?;
center.inbox.mutate(&scope, &id, Mutation::Archive).await?;
let tomorrow = jiff::Timestamp::now().as_second() + 86_400;
center.inbox.mutate(&scope, &id, Mutation::Snooze(tomorrow)).await?;

let owner = recipient.owner();
center.inbox.set_result(&owner, &id, Some(("Approved", &Default::default()))).await?;
center.inbox.set_result(&owner, &id, None).await?;
```

```go [Laravel Go]
# import (
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/date"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, user models.User, id string) *web.Response {
notification, err := notifications.Find(r, &user, id)
if err != nil {
	return web.Fail(err)
}

err = notification.MarkAsRead(r) // also marks it as seen
err = notification.MarkAsUnread(r)
err = notification.MarkAsSeen(r)
err = notification.Archive(r)
err = notification.Unarchive(r)
err = notification.Snooze(r, date.Now(r).AddDate(0, 0, 1))
err = notification.Unsnooze(r)
err = notification.Complete(r, "Approved")
err = notification.RevertResult(r)
# 	return web.Back()
# }
```

:::

For links opened from an email or a push, mark the notification as read and update the recipient’s open panels. Enable [changes in other sessions](/notification-center/real-time-updates#changes-in-other-sessions) to broadcast the change.

::: code-group

```php [Laravel PHP]
use InertiaUI\Notifications\Inbox;

Inbox::markAsRead($notification);
```

```rust [Laravel Rust]
# let id = String::new();
center.mark_as_read(&recipient, &id).await?;
```

```go [Laravel Go]
# import (
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, user models.User, id string) error {
_, err := notifications.MarkAsRead(r, &user, id)
# 	return err
# }
```

:::

Marking an already-read notification leaves the read time intact. The Rust method returns `true` when it marks a visible personal notification as read. Its ID can also be opened through the authenticated [push link](/notification-center/web-push#how-it-works). The Laravel Go function reports whether the notification was unread, and reports `false` for a notification that another user owns.

To customize the Eloquent model in a PHP application, extend `InertiaUI\Notifications\Models\InboxNotification` and set the `inbox.model` [configuration option](/notification-center/configuration).

## Action Results

A notification may show the result of an action once it ran, such as **Approved** in place of the **Approve** and **Decline** buttons. You may set it with the `result` method of the action:

::: code-group

```php [Laravel PHP]
// In the toInbox() method of an ExpenseSubmitted notification
return InboxMessage::make('Expense #:number needs your approval', ['number' => $this->expense->number])
    ->action(ToastAction::make('Approve')
        ->post(route('expenses.approve', $this->expense))
        ->result('Approved')
    )
    ->action(ToastAction::make('Decline')
        ->post(route('expenses.decline', $this->expense))
        ->result('Declined')
    );
```

```rust [Laravel Rust]
# let expense = Expense::default();
# let id = expense.id;
use inertiaui_notifications::{InboxMessage, toast::ToastAction};

let message = InboxMessage::new("Expense #:number needs your approval")
    .title_param("number", expense.number.clone())
    .try_action(ToastAction::new("Approve").post(format!("/expenses/{id}/approve"))
        .result("Approved"))?
    .try_action(ToastAction::new("Decline").post(format!("/expenses/{id}/decline"))
        .result("Declined"))?;
```

```go [Laravel Go]
# import (
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# func _(expense models.Expense) {
message := notifications.Message{
	Title:   "Expense #:number needs your approval",
	Replace: map[string]any{"number": expense.Number},
	Actions: []*notifications.Action{
		notifications.NewAction("Approve").
			Post(fmt.Sprintf("/expenses/%d/approve", expense.ID)).
			Result("Approved"),
		notifications.NewAction("Decline").
			Post(fmt.Sprintf("/expenses/%d/decline", expense.ID)).
			Result("Declined"),
	},
}
# 	_ = message
# }
```

:::

The result is saved once the action succeeds, including from the notification's [toast](/notification-center/sending-notifications#showing-a-toast). A failed action keeps its buttons. The result is translated with its replacements, like the title. An action that redirects back keeps the page's state and scroll position, as described in [Preserving State and Scroll](/toasts/actions#preserving-state-and-scroll).

### Completing Notifications on the Server

If another administrator approves the expense, update the stored result for every recipient of its [key](/notification-center/sending-notifications#replacing-a-notification) or [once key](/notification-center/sending-notifications#sending-a-notification-once). You can also limit the change to one recipient.

::: code-group

```php [Laravel PHP]
use InertiaUI\Notifications\Inbox;

// In the controller where another admin approves $expense...

// Every user who received the notification with this key...
Inbox::complete("expense-{$expense->id}", 'Approved by :name', ['name' => $request->user()->name]);

// One user, or one InboxNotification model...
Inbox::complete("expense-{$expense->id}", 'Approved', notifiable: $expense->submitter);
Inbox::complete($expense->submitter->inbox()->first(), 'Approved');
```

```rust [Laravel Rust]
# let expense = Expense::default();
# let admin = Person::default();
# let submitter = recipient.clone();
use inertiaui_notifications::store::KeyChange;

let key = format!("expense-{}", expense.id);
let replacements = [("name".into(), serde_json::json!(admin.name))].into_iter().collect();
center.change_by_key(None, &key, KeyChange::Result(Some(("Approved by :name", &replacements)))).await?;

// Limit a change to the submitter's recipient.
center.change_by_key(Some(&submitter), &key, KeyChange::Result(Some(("Approved", &Default::default())))).await?;
```

```go [Laravel Go]
# import (
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, user models.User, expense models.Expense, submitter models.User, notification *notifications.Notification) error {
// In the handler where another admin approves expense...
key := fmt.Sprintf("expense-%d", expense.ID)

// Every user who received the notification with this key...
_, err := notifications.Complete(r, key, "Approved by :name", map[string]any{"name": user.Name})

// One user, or one notification that notifications.Find returned...
_, err = notifications.CompleteFor(r, &submitter, key, "Approved")
err = notification.Complete(r, "Approved")
# 	return err
# }
```

:::

Clear the result to bring the action buttons back. The same recipient scope applies.

::: code-group

```php [Laravel PHP]
Inbox::revertResult("expense-{$expense->id}");
```

```rust [Laravel Rust]
# use inertiaui_notifications::store::KeyChange;
# let key = String::new();
center.change_by_key(None, &key, KeyChange::Result(None)).await?;
```

```go [Laravel Go]
# import (
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, expense models.Expense) error {
_, err := notifications.RevertResult(r, fmt.Sprintf("expense-%d", expense.ID))
# 	return err
# }
```

:::

With [changes in other sessions](/notification-center/real-time-updates#changes-in-other-sessions) turned on, open panels show both changes right away.

## Updating and Retracting Notifications

Update a sent notification when the underlying event changes, such as when a running build finishes. Identify it by its stable key and supply the new message.

::: code-group

```php [Laravel PHP]
use InertiaUI\Notifications\Inbox;
use InertiaUI\Notifications\InboxMessage;

Inbox::update("build-{$build->id}", InboxMessage::make('Build #:number passed', ['number' => $build->number])
    ->body('Deployed to production in :seconds seconds.', ['seconds' => $build->duration])
    ->url(route('builds.show', $build))
);
```

```rust [Laravel Rust]
# let build = Build::default();
use inertiaui_notifications::{Inbox, InboxMessage};

let message = InboxMessage::new("Build #:number passed")
    .title_param("number", build.number.clone())
    .body("Deployed to production in :seconds seconds.")
    .body_param("seconds", build.duration)
    .url(format!("/builds/{}", build.id));

Inbox::update(format!("build-{}", build.id), message).await?;
```

```go [Laravel Go]
# import (
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, build models.Build) error {
_, err := notifications.Update(r, fmt.Sprintf("build-%d", build.ID), notifications.Message{
	Title:       "Build #:number passed",
	Replace:     map[string]any{"number": build.Number},
	Body:        "Deployed to production in :seconds seconds.",
	BodyReplace: map[string]any{"seconds": build.Duration},
	URL:         fmt.Sprintf("/builds/%d", build.ID),
})
# 	return err
# }
```

:::

The new message replaces the title, body, icon, image, URL, actions, actor, toast type, and `with` data. The notification keeps its read, seen, archived, and snoozed state, its place in the list, its category, its group key, and its context.

A key can identify a copy for each recipient. To personalize an update, build the message from that recipient's data. On Laravel PHP, the closure receives each user who holds the key. On Laravel Rust, `Inbox::update_for` updates the copy of the user you pass. On Laravel Go, `notifications.UpdateFor` does the same.

::: code-group

```php [Laravel PHP]
Inbox::update("build-{$build->id}", fn (User $user) => InboxMessage::make('Your build #:number passed', [
    'number' => $build->number,
]));
```

```rust [Laravel Rust]
# use inertiaui_notifications::{Inbox, InboxMessage};
# let build = Build::default();
# let users: Vec<User> = Vec::new();
for user in &users {
    let message = InboxMessage::new("Your build #:number passed")
        .title_param("number", build.number.clone());

    Inbox::update_for(user, format!("build-{}", build.id), message).await?;
}
```

```go [Laravel Go]
# import (
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, build models.Build, users []models.User) error {
for _, user := range users {
	message := notifications.Message{
		Title:   "Your build #:number passed",
		Replace: map[string]any{"number": build.Number},
	}

	if _, err := notifications.UpdateFor(r, &user, fmt.Sprintf("build-%d", build.ID), message); err != nil {
		return err
	}
}
# 	return nil
# }
```

:::

Retract the notification from every inbox that received its key, or target a particular recipient.

::: code-group

```php [Laravel PHP]
// Every user who received the notification with the key...
Inbox::retract("build-{$build->id}");

// One user...
Inbox::retract("build-{$build->id}", $build->author);
```

```rust [Laravel Rust]
# use inertiaui_notifications::Inbox;
# let build = Build::default();
# let author = user;
// Every user who received the notification with the key...
Inbox::retract(format!("build-{}", build.id)).await?;

// One user...
Inbox::retract_for(&author, format!("build-{}", build.id)).await?;
```

```go [Laravel Go]
# import (
# 	"fmt"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(r *web.Request, build models.Build, author models.User) error {
key := fmt.Sprintf("build-%d", build.ID)

// Every user who received the notification with the key...
_, err := notifications.Retract(r, key)

// One user...
_, err = notifications.RetractFor(r, &author, key)
# 	return err
# }
```

:::

Retracting deletes the notification, whatever the [`actions` option](/notification-center/component#choosing-the-actions) says.

On Laravel Rust, `Inbox::update` and `Inbox::retract` broadcast each change on the user's default private channel. To reach an inbox route with its own channel, context, or locale, use `Inbox::update_for` and `Inbox::retract_for`, or pass a resolver to `center.change_by_key_with`. On Laravel Go, `notifications.Update`, `notifications.Retract` and their `For` variants broadcast each change on the private channel of the user who holds the notification.

With [changes in other sessions](/notification-center/real-time-updates#changes-in-other-sessions) turned on, open panels, [notification pages](/notification-center/notifications-page), and toasts update right away. Otherwise, a page shows them the next time it loads the list.

To read or change the notification that a key holds, look it up for its recipient. A notification that replaces another by its key keeps the other's ID. On Laravel PHP, query the user's `inbox` relation by its `unique_key` column. On Laravel Rust, `center.inbox.change_by_key` returns the items it changed, with their IDs. On Laravel Go, `notifications.FindByKey` returns the user's notification under a `Key` or `Once` key, with the same methods as the notification that `notifications.Find` returns.

### Channels That Already Sent

An email or desktop alert already delivered keeps its original content. A channel [waiting for a read](/notification-center/sending-notifications#waiting-for-a-read) skips a retracted notification. For an edited notification, the channel’s own mail or alert builder determines what is sent.

## Importing Past Notifications

To import past notifications, supply the original recipient, UUID, type, message and sent time. Include a read time for items the recipient already opened. On Laravel Go, the message's `ID` and `Type` fields hold the notification's UUID and type, and the read time is a `*time.Time` that stays nil for an unread notification.

::: code-group

```php [Laravel PHP]
use InertiaUI\Notifications\Inbox;
use InertiaUI\Notifications\InboxMessage;

// In a command that imports the notifications of $user...

foreach ($user->notifications()->oldest()->cursor() as $notification) {
    $message = InboxMessage::make($notification->data['title'])
        ->body($notification->data['body'] ?? null)
        ->url($notification->data['url'] ?? null);

    Inbox::import(
        $user,
        $notification->id,
        $notification->type,
        $message,
        sentAt: $notification->created_at,
        readAt: $notification->read_at,
    );
}
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let historical_notifications: Vec<HistoricalNotification> = Vec::new();
for row in historical_notifications {
    let mut message = InboxMessage::new(row.title);
    message.body = row.body;
    message.url = row.url;
    center.inbox.import(
        &recipient.owner(), &row.id, &row.kind, &message,
        row.created_at.as_second(), row.read_at.map(|t: jiff::Timestamp| t.as_second()),
    ).await?;
}
```

```go [Laravel Go]
# import (
# 	"context"
# 	"time"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# type HistoricalNotification struct {
# 	ID, Type, Title, Body, URL string
# 	CreatedAt                  time.Time
# 	ReadAt                     *time.Time
# }
#
# func _(ctx context.Context, user models.User, past []HistoricalNotification) error {
// In a command that imports the notifications of user...
for _, row := range past {
	message := notifications.Message{
		ID:    row.ID,
		Type:  row.Type,
		Title: row.Title,
		Body:  row.Body,
		URL:   row.URL,
	}

	if err := notifications.Import(ctx, &user, message, row.CreatedAt, row.ReadAt); err != nil {
		return err
	}
}
# 	return nil
# }
```

:::

The package stores each notification as it happened. It shows no toast, broadcasts no arrival, and sends no push, and the [throttle](/notification-center/real-time-updates#throttling-a-category), the [notification hours](/preferences/notification-hours), and [collapsing](/notification-center/sending-notifications#collapsing-notifications) leave it alone. The notification counts as seen at the time it was sent, so the bell does not count the imported notifications as new. Those without a read time still count as unread.

Importing a notification again returns the stored one unchanged, so you may run an import more than once without undoing what users did since, such as reading a notification. A message with a [`once` key](/notification-center/sending-notifications#sending-a-notification-once) that the user already has is not imported, and a message for a team keeps its [context](/notification-center/teams-and-tenants).

> [!WARNING] Pruning
> [Retention](/notification-center/configuration#pruning) applies to imported notifications using their original sent time. Choose a cutoff that retains the history you intend to display.
