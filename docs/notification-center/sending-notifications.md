---
title: Sending Notifications
description: Send Laravel notifications to the notification center with the inbox channel and an InboxMessage. Translate them, show a toast, wait for a read before sending other channels, send a notification once, and collapse the notifications about one thing.
---

# Sending Notifications

Send notifications through the inbox channel and build their content with `InboxMessage`. Give the message a title and add the body, destination, actions and category that the recipient should see.

::: code-group

```php [Laravel PHP]
use Illuminate\Notifications\Notification;
use InertiaUI\Notifications\InboxMessage;
use InertiaUI\Notifications\ToastAction;

class InvoicePaid extends Notification
{
    public function __construct(public Invoice $invoice) {}

    public function via(object $notifiable): array
    {
        return ['inbox', 'mail'];
    }

    public function toInbox(object $notifiable): InboxMessage
    {
        return InboxMessage::make('Invoice :number paid', ['number' => $this->invoice->number])
            ->body('Paid by card.')
            ->url(route('invoices.show', $this->invoice))
            ->action(ToastAction::make('Send receipt')->post(route('invoices.receipt', $this->invoice)))
            ->category('billing');
    }
}
```

```rust [Laravel Rust]
use inertiaui_notifications::{Inbox, InboxDelivery, InboxMessage, ToastAction};
use laravel::notification;

struct InvoicePaid {
    invoice_id: i64,
    number: String,
}

#[laravel::notification]
impl InvoicePaid {
    #[via(Inbox)]
    fn inbox(&self, _: &User) -> laravel::Result<InboxDelivery> {
        let message = InboxMessage::new("Invoice :number paid")
            .title_param("number", self.number.as_str())
            .body("Paid by card.")
            .url(format!("/invoices/{}", self.invoice_id))
            .try_action(ToastAction::new("Send receipt")
                .post(format!("/invoices/{}/receipt", self.invoice_id)))?
            .category("billing");

        Ok(InboxDelivery::new("invoice-paid", message))
    }
}
```

```go [Laravel Go]
package notifications

import (
	"context"
	"fmt"

	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/notification"

	"app/models"
)

type InvoicePaid struct {
	Invoice models.Invoice
}

func (n InvoicePaid) Messages(ctx context.Context, user *models.User) (notification.Messages, error) {
	url := fmt.Sprintf("/invoices/%d", n.Invoice.ID)

	return notification.Messages{
		Channels: []any{notifications.Message{
			Type:    "invoice-paid",
			Title:   "Invoice :number paid",
			Replace: map[string]any{"number": n.Invoice.Number},
			Body:    "Paid by card.",
			URL:     url,
			Actions: []*notifications.Action{
				notifications.NewAction("Send receipt").Post(url + "/receipt"),
			},
			Category: "billing",
		}},
	}, nil
}
```

:::

In PHP the channel calls `toInbox` and requires an `InboxMessage`. A missing method or invalid return value raises a `LogicException`. In Rust, `InboxDelivery::new` gives each prepared message a UUID. Laravel stores it in the queued payload and reuses it on every job retry. To identify the same event across separate calls to `send` or `queue`, use `InboxDelivery::with_id(event_uuid, "invoice-paid", message)`. On Laravel Go, each send of a message without an `ID` gets a UUID, which a queued notification keeps on every retry. To identify the same event across separate calls to `notification.Send` or `notification.Queue`, set the message's `ID` to a UUID, such as `str.UUID()`. The notification center's routes only match UUIDs, so `Validate` returns an error for any other `ID`.

In PHP, run `php artisan make:inbox-notification InvoicePaid` to generate the notification in `app/Notifications`. The generator includes the `inbox` channel and the trait for delayed delivery. In Rust, `#[laravel::notification]` builds the channel implementation from the method marked `#[via(Inbox)]`. On Laravel Go, the notification's `Messages` method returns a `notifications.Message` in its `Channels`, which Laravel sends through the package's inbox channel.

Deliver the notification to its recipient.

::: code-group

```php [Laravel PHP]
$invoice = Invoice::find(1);

$invoice->user->notify(new InvoicePaid($invoice));
```

```rust [Laravel Rust]
# use laravel::notification;
# let invoice = Invoice::default();
let paid = InvoicePaid {
    invoice_id: invoice.id,
    number: invoice.number.clone(),
};
notification::to(&user).send(paid).await?;
```

```go [Laravel Go]
# package invoices
#
# import (
# 	"go.laravel.com/notification"
# 	"go.laravel.com/web"
#
# 	"app/models"
# 	"app/notifications"
# )
#
# func _(r *web.Request, user models.User, invoice models.Invoice) error {
err := notification.Send(r, notifications.InvoicePaid{Invoice: invoice}, &user)
# return err
# }
```

:::

To send another channel alongside the inbox copy, apply the same delivery rules to it. PHP integrates those rules with [Laravel notifications](https://laravel.com/docs/notifications). In Rust, check `center.delivery_decision` in your mail or other external channel job. On Laravel Go, call `notifications.Decide` before you send the other channel, and send only on `notifications.DecisionSend`. A `notifications.DecisionHeld` decision means a [digest](/preferences/digests) sends the notification later.

## Available Methods

Use the message builder to describe what the user sees and how later deliveries affect the stored row. On Laravel Go, these are the fields of `notifications.Message`.

| Laravel PHP | Laravel Rust | Laravel Go | Purpose |
| --- | --- | --- | --- |
| `make($title, $replace)` | `new(title)`, `title_param(name, value)` | `Title`, `Replace` | Set the title and its [translation replacements](#translation). |
| `body($body, $replace)` | `body(body)`, `body_param(name, value)` | `Body`, `BodyReplace` | Add text below the title and its replacements. |
| `url($url)` | `url(url)` | `URL` | Visit this URL with Inertia when the user opens the notification and marks it as read. |
| `action($action, $url)`, `actions($actions)` | `try_action(action)?`, `action(json)` | `Actions` | Add [action buttons](/toasts/actions). PHP also accepts a label and URL. |
| `icon($icon)` | `icon(name)` | `Icon` | Select an icon from the component’s `icons` prop or an [icon resolver](/icons). |
| `image($url)` | `image(url)` | `Image` | Display an image below the body. |
| `actor($actor, $name, $avatar)` | `actor(Actor { key, name, avatar })` | `Actor` with `Key`, `Name` and `Avatar` | Identify who caused the notification. PHP can read the name and avatar from a model. Every backend accepts a name for an external actor such as a service. |
| `category($category)` | `category(category)` | `Category` | Use a [category filter](/notification-center/component#filtering-by-category) and the user’s [channel preferences](/preferences/setup). |
| `group($key)` | `group(key)` | `Group` | [Group related notifications](/notification-center/component#grouping) in the panel. |
| `for($context)` | `context(key)` | `Context` | Associate the notification with a [team or tenant](/notification-center/teams-and-tenants). |
| `key($key)` | `key(key)` | `Key` | [Replace a stored notification](#replacing-a-notification) using a stable key. |
| `once($key)` | `once(key)` | `Once` | Deliver [once per recipient](#sending-a-notification-once). |
| `mention($mention)` | `mention()` or `mention` field | `Mention` | Reach a user directly in a [muted thread](/notification-center/component#muting-threads). |
| `collapse($minutes)` | `collapse(minutes)` | `Collapse`, a `time.Duration` of whole seconds | [Collapse later notifications](#collapsing-notifications) in the same group for this many minutes. PHP defaults to 60. |
| `toast($type)` | `toast(kind)` | `Toast` | [Show the notification as a toast](#showing-a-toast). |
| `push($push)` | `push()` or `push` field | `Push` | Send [web push](/notification-center/web-push) to subscribed devices. |
| `unlessReadWithin($minutes, $channels)` | `unless_read_within(minutes, channels)?` | `UnlessReadWithin`, a `time.Duration` of whole seconds, and `WaitingChannels` | [Wait for a read](#waiting-for-a-read) before sending the named channels. |
| `with($data)` | `with(data)` | `Data` | Attach extra frontend data, available as `item.data`. |

## Translation

Store translation keys and replacements on the message so the title, body and action labels can be rendered in the reader’s current locale.

::: code-group

```php [Laravel PHP]
// In the toInbox() method of an InvoicePaid notification
return InboxMessage::make('invoices.paid', ['number' => $this->invoice->number])
    ->body('invoices.paid_by', ['method' => 'card'])
    ->action(ToastAction::make('invoices.receipt')->url(route('invoices.receipt', $this->invoice)));
```

```rust [Laravel Rust]
# use inertiaui_notifications::{InboxMessage, ToastAction};
# let invoice = Invoice::default();
# let receipt_url = String::new();
let message = InboxMessage::new("invoices.paid")
    .title_param("number", invoice.number.clone())
    .body("invoices.paid_by")
    .body_param("method", "card")
    .try_action(ToastAction::new("invoices.receipt").url(receipt_url))?;
```

```go [Laravel Go]
# import (
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# func _(invoice models.Invoice, receiptURL string) {
message := notifications.Message{
	Title:       "invoices.paid",
	Replace:     map[string]any{"number": invoice.Number},
	Body:        "invoices.paid_by",
	BodyReplace: map[string]any{"method": "card"},
	Actions: []*notifications.Action{
		notifications.NewAction("invoices.receipt").URL(receiptURL),
	},
}
# 	_ = message
# }
```

:::

PHP resolves keys through Laravel’s translator. In Rust, set `recipient.translate` to a closure that resolves keys in the reader’s locale. A queued Rust delivery carries the recipient identity and locale. For translated worker-generated messages, resolve the locale in the job or supply translated content. On Laravel Go, the `cfg.Translate` function resolves keys, with the request that reads the notification as its context.

A user who changes language sees previously stored notifications in the new language. Text without a translation keeps its original wording. Toasts, emails and broadcasts use the locale in effect when they are sent.

## Showing a Toast

You may show the notification as a toast as well using the `toast` method of the message:

::: code-group

```php [Laravel PHP]
use InertiaUI\Notifications\ToastType;

InboxMessage::make('Deployment finished')->toast(ToastType::Success);
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
let message = InboxMessage::new("Deployment finished").toast("success");
```

```go [Laravel Go]
# import notifications "github.com/inertiaui/notifications/go"
#
# func _() {
message := notifications.Message{
	Title: "Deployment finished",
	Toast: notifications.ToastSuccess,
}
# 	_ = message
# }
```

:::

The package flashes the toast when the notification is sent during a request of the user who receives it, such as after a form submission. With [real-time updates](/notification-center/real-time-updates), the toast also shows when the notification arrives in the browser. Both toasts share one ID, so the user sees the toast only once.

Use a built-in type such as `success` or the name of a [custom type](/toasts/custom-toasts#custom-types), such as `deployment`. For an info toast, use `toast()` in PHP or `toast("info")` in Rust. On Laravel Go, set `Toast` to `notifications.ToastInfo`. A message with a URL and no actions gets a **View** action. Its alternative text, "Also in your notifications.", tells screen reader users where else to find the notification.

The panel of the `NotificationCenter` shows the same notifications. Opening the panel closes their toasts, except one whose action is still running, and notifications that arrive while the panel is open show no toast. A notification sent during the user's own request while the panel is open shows in the panel instead of as a toast, also without real-time updates.

## Waiting for a Read

To send a reminder only if a notification is still unread, choose the waiting channels and how long they should wait. The inbox copy arrives immediately.

::: code-group

```php [Laravel PHP]
// In the toInbox() method of an InvoicePaid notification
return InboxMessage::make('Invoice :number paid', ['number' => $this->invoice->number])
    ->unlessReadWithin(minutes: 10, channels: ['mail']);
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let invoice = Invoice::default();
let message = InboxMessage::new("Invoice :number paid")
    .title_param("number", invoice.number.clone())
    .unless_read_within(10, vec!["mail".into()])?;
```

```go [Laravel Go]
# import (
# 	"time"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# func _(invoice models.Invoice) {
message := notifications.Message{
	Title:            "Invoice :number paid",
	Replace:          map[string]any{"number": invoice.Number},
	UnlessReadWithin: 10 * time.Minute,
	WaitingChannels:  []string{"mail"},
}
# 	_ = message
# }
```

:::

The notification center stores the notification right away. Ten minutes later, the `mail` channel sends only when the notification is still unread. Seeing or archiving the notification does not count as reading it. Any channel except `inbox` may wait, and so may the [push](/notification-center/web-push#waiting-for-a-read) of the message.

### Queueing the Notification

Schedule the waiting channel for the end of the delay. PHP notifications use `ShouldQueue` and `InteractsWithInbox`. Rust applications enqueue the external channel job with the delay returned by `read_delay`. Laravel Go applications set the message's `ID`, such as to `str.UUID()`, so the inbox copy and the channel's job share it, and queue the job with a delay of `UnlessReadWithin`.

::: code-group

```php [Laravel PHP]
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Notifications\Notification;
use InertiaUI\Notifications\Concerns\InteractsWithInbox;

class InvoicePaid extends Notification implements ShouldQueue
{
    use InteractsWithInbox, Queueable;

    public function via(object $notifiable): array
    {
        return ['inbox', 'mail'];
    }

    // toInbox()...
}
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let id = String::new();
# let message = InboxMessage::new("Invoice paid");
// Deliver the inbox copy before enqueuing the external channel job.
center.deliver(&recipient, &id, "invoice-paid", &message).await?;
let delay_minutes = message.read_delay("mail").unwrap_or(0);
// Enqueue your application's mail job for that delay, carrying id and message.
```

```go [Laravel Go]
# package invoices
#
# import (
# 	"context"
#
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/notification"
# 	"go.laravel.com/queue"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# type InvoicePaid struct{ Message notifications.Message }
#
# func (n InvoicePaid) Messages(context.Context, *models.User) (notification.Messages, error) {
# 	return notification.Messages{Channels: []any{n.Message}}, nil
# }
#
# type SendInvoicePaidMail struct {
# 	User    models.User `queue:"model"`
# 	Message notifications.Message
# }
#
# func (SendInvoicePaidMail) Handle(context.Context) error { return nil }
#
# func _(r *web.Request, user models.User, paid InvoicePaid, message notifications.Message) *web.Response {
// paid is an InvoicePaid notification whose Channels hold message.
// Deliver the inbox copy before you queue the mail job.
if err := notification.Send(r, paid, &user); err != nil {
	return web.Fail(err)
}

// Queue your application's mail job for the end of the wait, with the same message.
_, err := queue.Delay(message.UnlessReadWithin).
	Dispatch(r, SendInvoicePaidMail{User: user, Message: message})
if err != nil {
	return web.Fail(err)
}
# 	return web.Back()
# }
```

:::

The PHP trait delays the waiting channels in its own `withDelay` method. The other channels keep the delay of a `withDelay` method on a parent class, or else the delay that the notification sets with the `delay` method or the `Delay` attribute. A `withDelay` method on a parent or child class must use the signature of the trait's method, `withDelay(object $notifiable, string $channel): mixed`, or PHP refuses to load the class.

When your notification defines its own PHP `withDelay` method, keep the delay returned by `inboxDelay` for the waiting channels. A Rust worker calls `delivery_decision` when the job runs and sends only on `DeliveryDecision::Send`. A Laravel Go job calls `notifications.Decide` with the same message and sends only on `notifications.DecisionSend`.

::: code-group

```php [Laravel PHP]
class InvoicePaid extends Notification implements ShouldQueue
{
    use InteractsWithInbox, Queueable;

    public function withDelay(object $notifiable, string $channel): mixed
    {
        return $this->inboxDelay($notifiable, $channel) ?? ['sms' => now()->addMinutes(5)];
    }
}
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let id = String::new();
# let message = InboxMessage::new("Invoice paid");
use inertiaui_notifications::digest::DeliveryDecision;

// Inside the mail job, after the delay.
let decision = center.delivery_decision(
    &recipient, &id, "invoice-paid", &message, "mail", true,
).await?;
if decision == DeliveryDecision::Send {
    // Deliver mail through your application's transport.
}
```

```go [Laravel Go]
# package invoices
#
# import (
# 	"context"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
type SendInvoicePaidMail struct {
	User    models.User `queue:"model"`
	Message notifications.Message
}

func (j SendInvoicePaidMail) Handle(ctx context.Context) error {
	decision, err := notifications.Decide(ctx, &j.User, j.Message, "mail")
	if err != nil {
		return err
	}

	if decision == notifications.DecisionSend {
		// Send the mail through your application's mailer.
	}

	return nil
}
```

:::

A PHP waiting channel throws a `LogicException` once it sends without having waited, such as for a notification:

- That does not implement `ShouldQueue` or does not use the `InteractsWithInbox` trait.
- That you send with `notifyNow`.
- Whose `withDelay` method leaves out `inboxDelay`.
- Whose `via` method leaves out the `inbox` channel, which stores the notification that the waiting channels check. Laravel's `database` channel does not count.

The `notify` and `notifyNow` methods throw the exception for a channel that runs without a queue worker, such as on the `sync` queue. A queue worker reports it as a failed job.

## Sending a Notification Once

You may store and send a notification only once per user, even when the code that sends it runs twice, such as a retried job or a webhook that arrives twice. Pass a key that names the notification to the `once` method:

::: code-group

```php [Laravel PHP]
// In the toInbox() method of an InvoicePaid notification
return InboxMessage::make('Invoice :number paid', ['number' => $this->invoice->number])
    ->once("invoice-{$this->invoice->id}-paid");
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let invoice = Invoice::default();
let message = InboxMessage::new("Invoice paid").once(format!("invoice-{}-paid", invoice.id));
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
# func _(invoice models.Invoice) {
message := notifications.Message{
	Title: "Invoice paid",
	Once:  fmt.Sprintf("invoice-%d-paid", invoice.ID),
}
# 	_ = message
# }
```

:::

The package stores no later notification with the same key for the same user, and none of its channels send, such as `mail`. A unique index on the `unique_key` column holds the key per user, even for notifications sent at the same time, until [pruning](/notification-center/configuration#pruning) deletes the notification.

The stored notification holds the key. A user who turned off the notification center for the notification's category has no stored notification, so the other channels send each time.

## Replacing a Notification

You may keep one notification per thing, such as one per export, that each later notification about it replaces. Pass a key that names the thing to the `key` method:

::: code-group

```php [Laravel PHP]
// In the toInbox() method of an ExportStarted notification
return InboxMessage::make('Exporting your files…')
    ->key("export-{$this->export->id}");

// In the toInbox() method of an ExportReady notification
return InboxMessage::make('Your files are ready')
    ->url(route('exports.download', $this->export))
    ->key("export-{$this->export->id}");
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let export = Record::default();
let key = format!("export-{}", export.id);
let started = InboxMessage::new("Exporting your files…").key(&key);
let ready = InboxMessage::new("Your files are ready")
    .url(format!("/exports/{}/download", export.id))
    .key(&key);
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
# func _(export models.Export) {
key := fmt.Sprintf("export-%d", export.ID)

started := notifications.Message{Title: "Exporting your files…", Key: key}
ready := notifications.Message{
	Title: "Your files are ready",
	URL:   fmt.Sprintf("/exports/%d/download", export.ID),
	Key:   key,
}
# 	_, _ = started, ready
# }
```

:::

The first notification with the key is stored as a new one. A later notification with the same key for the same user replaces it instead of adding one, also when it is another notification class. The notification takes the new message, type, category, group key, and context, and moves to the top as unread, so the bell counts it once. It comes back from the archive or a snooze, and loses the result of an earlier action.

Replacing an item applies the usual [throttle](/notification-center/real-time-updates#throttling-a-category), [notification hours](/preferences/notification-hours) and channel preferences. To edit the content quietly and keep the item in place, [update the stored notification](/notification-center/reading-and-changing#updating-and-retracting-notifications).

A notification that a later one replaced no longer sends what still waits, since the notification center shows the later message in its place. That covers its channels that [wait for a read](#waiting-for-a-read), its mail held for a [digest](/preferences/digests), and its delayed [push](/notification-center/web-push). Its other channels send as usual.

### Replacing a Notification Once

A notification with a key may also call the `once` method, for code that may send it twice, such as a retried job or a webhook that arrives twice. The stored notification remembers every `once` key that replaced it, so a notification whose `once` key replaced it before doesn't replace it again, and none of its channels send:

::: code-group

```php [Laravel PHP]
// In the toInbox() method of an ExportReady notification
return InboxMessage::make('Your files are ready')
    ->key("export-{$this->export->id}")
    ->once("export-{$this->export->id}:ready");
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let export = Record::default();
let message = InboxMessage::new("Your files are ready")
    .key(format!("export-{}", export.id))
    .once(format!("export-{}:ready", export.id));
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
# func _(export models.Export) {
message := notifications.Message{
	Title: "Your files are ready",
	Key:   fmt.Sprintf("export-%d", export.ID),
	Once:  fmt.Sprintf("export-%d:ready", export.ID),
}
# 	_ = message
# }
```

:::

The notification remembers its `once` keys until it is retracted or [pruned](/notification-center/configuration#pruning), and a later notification stores a new one then. A user who turned off the notification center for the category stores nothing, so the notifications sent to that user meanwhile don't remember their `once` keys, and a replay of one sends its other channels again.

> [!NOTE] Keys and once()
> The `key` and `once` methods share the `unique_key` column. A notification stored with a `once` key alone holds that key, and so does a notification stored with a `key`: a later notification that gives the same key to the other method is neither stored nor sent.

## Collapsing Notifications

You may collapse the notifications about one thing into one notification, such as the comments on a pull request, so the bell counts one notification instead of one per comment. Give the message a group key and call the `collapse` method with the minutes that later notifications collapse into it:

::: code-group

```php [Laravel PHP]
// In the toInbox() method of a CommentPosted notification
$comment = $this->comment;

return InboxMessage::make(':name commented on pull request #:number', [
    'name' => $comment->author->name,
    'number' => $comment->pullRequest->number,
])
    ->actor($comment->author)
    ->group("pull-request:{$comment->pullRequest->id}")
    ->collapse(minutes: 60);
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# let comment = Comment::default();
use inertiaui_notifications::inbox::Actor;

let actor = Actor {
    key: Some(comment.author_id.to_string()),
    name: Some(comment.author_name.clone()),
    avatar: comment.author_avatar.clone(),
};
let message = InboxMessage::new(":name commented on pull request #:number")
    .title_param("name", comment.author_name.as_str())
    .title_param("number", comment.pull_request_number)
    .actor(actor)
    .group(format!("pull-request:{}", comment.pull_request_id))
    .collapse(60);
```

```go [Laravel Go]
# import (
# 	"fmt"
# 	"strconv"
# 	"time"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# func _(comment models.Comment) {
message := notifications.Message{
	Title: ":name commented on pull request #:number",
	Replace: map[string]any{
		"name":   comment.AuthorName,
		"number": comment.PullRequestNumber,
	},
	Actor: &notifications.Actor{
		Key:    strconv.FormatInt(comment.AuthorID, 10),
		Name:   comment.AuthorName,
		Avatar: comment.AuthorAvatar,
	},
	Group:    fmt.Sprintf("pull-request:%d", comment.PullRequestID),
	Collapse: 60 * time.Minute,
}
# 	_ = message
# }
```

:::

On Laravel Go, `Collapse` is a `time.Duration`. For the next 60 minutes, a notification with the same group key updates the stored one instead of adding one. It takes the new message, moves to the top as unread, and keeps the newest actors, such as "Sophie and 3 others". After 60 minutes, the next notification starts a new one.

### Naming Every Actor

The title of the collapsed notification is the newest message's, so a title that names one actor reads as if only that actor commented. To name all of them, write `:actors` in the title instead:

::: code-group

```php [Laravel PHP]
// In the toInbox() method of a CommentPosted notification
$comment = $this->comment;

return InboxMessage::make(':actors commented on pull request #:number', [
    'number' => $comment->pullRequest->number,
])
    ->actor($comment->author)
    ->group("pull-request:{$comment->pullRequest->id}")
    ->collapse(minutes: 60);
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxMessage;
# use inertiaui_notifications::inbox::Actor;
# let comment = Comment::default();
# let actor = Actor::default();
let message = InboxMessage::new(":actors commented on pull request #:number")
    .title_param("number", comment.pull_request_number)
    .actor(actor)
    .group(format!("pull-request:{}", comment.pull_request_id))
    .collapse(60);
```

```go [Laravel Go]
# import (
# 	"fmt"
# 	"time"
#
# 	notifications "github.com/inertiaui/notifications/go"
#
# 	"app/models"
# )
#
# func _(comment models.Comment, actor *notifications.Actor) {
message := notifications.Message{
	Title:    ":actors commented on pull request #:number",
	Replace:  map[string]any{"number": comment.PullRequestNumber},
	Actor:    actor,
	Group:    fmt.Sprintf("pull-request:%d", comment.PullRequestID),
	Collapse: 60 * time.Minute,
}
# 	_ = message
# }
```

:::

The package replaces `:actors` with the names, newest first, such as "Sophie", "Sophie and Maria", or "Sophie and 3 others". The panel, full list, toasts, pushes and [digests](/preferences/digests) use the same title. Add `:name and :other` and `:name and :count others` to your application’s translations.

Notifications only collapse into one that is still in the inbox and belongs to the same [context](/notification-center/teams-and-tenants), not one the user archived or snoozed. Each notification still sends its other channels, such as `mail`. A [digest](/preferences/digests) lists the notifications that collapsed into one only once, with the newest message.

> [!WARNING] Group keys, key(), and once()
> A message without a group key, or with a [`key`](#replacing-a-notification) or a [`once` key](#sending-a-notification-once), cannot collapse. The store rejects invalid combinations in every backend.
