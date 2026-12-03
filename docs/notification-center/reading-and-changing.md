---
title: Reading and Changing Notifications
description: Read, count, and change a user’s stored notifications. Keep the results of actions, update or retract sent notifications, and import past ones.
---

# Reading and Changing Notifications

Read a recipient’s inbox summary to get its unread and unseen counts. Both include visible announcements and exclude archived and snoozed items. In Laravel Rust, pass a user that implements `Receives<Inbox>`. Its route supplies the active context and audiences.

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

:::

If you already have a Rust `NotificationCenter` and a `Recipient`, use `center.counts_for(&recipient).await?` for the same counts.

Filter the notifications according to the state you want to inspect. PHP exposes model query scopes. In Rust, pass the built-in filter name in `ListOptions` or inspect the timestamps of a returned item.

| State | Laravel PHP | Laravel Rust |
| --- | --- | --- |
| Active | `active()` | `"all"` filter |
| Unread or read | `unread()`, `read()` | `"unread"` for active unread items, `readAt` for an individual item |
| Unseen | `unseen()` | Inspect `seenAt` |
| Snoozed until a future time | `snoozed()` | `"snoozed"` filter |
| Archived | `archived()` | `"archived"` filter |

Mark an item as read, snooze it until a given time, or save the result of an action. Scope the operation to the recipient whose state you intend to change.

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

:::

Marking an already-read notification leaves the read time intact. The Rust method returns `true` when it marks a visible personal notification as read. Its ID can also be opened through the authenticated [push link](/notification-center/web-push#how-it-works).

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

:::

The new message replaces the title, body, icon, image, URL, actions, actor, toast type, and `with` data. The notification keeps its read, seen, archived, and snoozed state, its place in the list, its category, its group key, and its context.

A key can identify a copy for each recipient. To personalize an update, build the message from that recipient's data. On Laravel PHP, the closure receives each user who holds the key. On Laravel Rust, `Inbox::update_for` updates the copy of the user you pass.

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

:::

Retracting deletes the notification, whatever the [`actions` option](/notification-center/component#choosing-the-actions) says.

On Laravel Rust, `Inbox::update` and `Inbox::retract` broadcast each change on the user's default private channel. To reach an inbox route with its own channel, context, or locale, use `Inbox::update_for` and `Inbox::retract_for`, or pass a resolver to `center.change_by_key_with`.

With [changes in other sessions](/notification-center/real-time-updates#changes-in-other-sessions) turned on, open panels, [notification pages](/notification-center/notifications-page), and toasts update right away. Otherwise, a page shows them the next time it loads the list.

### Channels That Already Sent

An email or desktop alert already delivered keeps its original content. A channel [waiting for a read](/notification-center/sending-notifications#waiting-for-a-read) skips a retracted notification. For an edited notification, the channel’s own mail or alert builder determines what is sent.

## Importing Past Notifications

To import past notifications, supply the original recipient, UUID, type, message and sent time. Include a read time for items the recipient already opened.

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

:::

The package stores each notification as it happened. It shows no toast, broadcasts no arrival, and sends no push, and the [throttle](/notification-center/real-time-updates#throttling-a-category), the [notification hours](/preferences/notification-hours), and [collapsing](/notification-center/sending-notifications#collapsing-notifications) leave it alone. The notification counts as seen at the time it was sent, so the bell does not count the imported notifications as new. Those without a read time still count as unread.

Importing a notification again returns the stored one unchanged, so you may run an import more than once without undoing what users did since, such as reading a notification. A message with a [`once` key](/notification-center/sending-notifications#sending-a-notification-once) that the user already has is not imported, and a message for a team keeps its [context](/notification-center/teams-and-tenants).

> [!WARNING] Pruning
> [Retention](/notification-center/configuration#pruning) applies to imported notifications using their original sent time. Choose a cutoff that retains the history you intend to display.
