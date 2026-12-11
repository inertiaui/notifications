---
title: Toast Actions
description: Add buttons to toasts that visit a URL with Inertia, send a POST, PUT, PATCH, or DELETE request, dispatch a browser event, or run a callback in Vue or React.
---

<script setup>
import DocsExample from '../.vitepress/theme/components/DocsExample.vue'
import LiveToastActionDemo from '../.vitepress/theme/components/LiveToastActionDemo.vue'
</script>

# Toast Actions

Add an action button to let the user act on a toast. For an Inertia link, give the action a label and a destination.

::: code-group

```php [Laravel PHP]
Toast::success('Invoice sent')
    ->action('View invoice', route('invoices.show', $invoice))
    ->flash();
```

```rust [Laravel Rust]
# let invoice = Invoice::default();
use inertiaui_notifications::Toast;

Toast::success("Invoice sent")
    .action(("View invoice", format!("/invoices/{}", invoice.id)))
    .flash()?;
```

```go [Laravel Go]
package invoices

import (
	"fmt"

	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/model"
	"go.laravel.com/web"

	"app/models"
)

func Send(r *web.Request) *web.Response {
	invoice, err := model.FromRoute[models.Invoice](r, "invoice")
	if err != nil {
		return web.Fail(err)
	}

	// Send the invoice...

	notifications.Success("Invoice sent").
		Action(notifications.NewAction("View invoice").URL(fmt.Sprintf("/invoices/%d", invoice.ID))).
		Flash(r)

	return web.Back()
}
```

:::

To send a request such as Undo, build an action with its HTTP method and URL.

::: code-group

```php [Laravel PHP]
use InertiaUI\Notifications\ToastAction;

Toast::make('Message archived')
    ->action(ToastAction::make('Undo')
        ->post(route('messages.restore', $message))
    )
    ->flash();
```

```rust [Laravel Rust]
# use inertiaui_notifications::Toast;
# let message = Record::default();
use inertiaui_notifications::ToastAction;

Toast::new("Message archived")
    .action(ToastAction::new("Undo").post(format!("/messages/{}/restore", message.id)))
    .flash()?;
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
# func _(r *web.Request, message models.Message) {
notifications.NewToast("Message archived").
	Action(notifications.NewAction("Undo").Post(fmt.Sprintf("/messages/%d/restore", message.ID))).
	Flash(r)
# }
```

:::

Choose the action behavior and visit options your button needs.

| Laravel PHP | Laravel Rust | Laravel Go | Description |
| --- | --- | --- | --- |
| `url($url)` | `url(url)` | `URL(url)` | Visit the URL with Inertia. Actions that visit with GET render as links. |
| `post($url, $data)`, `put()`, `patch()`, `delete()` | `post(url).data(fields)`, `put`, `patch`, `delete` | `Post(url, data)`, `Put`, `Patch`, `Delete` | Visit the URL with another method and data. |
| `external()` | `external()` | `External()` | Load the URL in the browser instead of visiting it with Inertia, such as for a download or another site. |
| `openUrlInNewTab()` | `open_url_in_new_tab()` | `OpenURLInNewTab()` | Open the URL in a new tab. |
| `event($name, $payload)` | `event(name, payload)` | `Event(name, payload)` | Dispatch a `CustomEvent` with this name on `window`, with the payload as its `detail`. |
| `preserveScroll()`, `preserveState()`, `only([...])` | `preserve_scroll(true)`, `preserve_state(true)`, `only(props)` | `PreserveScroll()`, `PreserveState()`, `Only(props...)` | Options for the Inertia visit. See [Preserving State and Scroll](#preserving-state-and-scroll). |
| `keepOpen()` | `keep_open()` | `KeepOpen()` | Keep the toast open after the action ran. |
| `altText($text)` | `alt_text(text)` | `AltText(text)` | Tell screen reader users how to do the same without the toast, such as "Undo from the Trash page". A toast whose actions all have one closes after its duration. |
| `result($text, $replace)` | `result(text)` | `Result(text, replace)` | Set what a notification shows in place of its actions once this action succeeds, such as "Approved". See [Action Results](/notification-center/reading-and-changing#action-results). |

Give each action a URL or an event. External links and links that open a new tab must use GET. Flashing an invalid action raises a `LogicException` in PHP or returns a `ToastError` in Rust. On Laravel Go, the `Flash` method panics on an invalid action.

While the visit runs, the button shows a spinner and the toast stays open. The toast closes once the visit succeeds, and stays open after a failed visit so the user may try again.

A toast with actions stays open until the user dismisses it, unless you set a duration or give every action alternative text explaining where else to do the same.

> [!WARNING] Actions need a fallback
> A toast may close before a keyboard or screen reader user reaches it. Make sure the user can do the same thing somewhere else in your app.

## Preserving State and Scroll

An action that sends a POST, PUT, PATCH, or DELETE request keeps the page's state and scroll position once it lands on the page the user is on, such as an Undo that redirects back. Inertia updates the page with the new props instead of mounting it again, so form input stays and animations do not restart. An action that lands on another page, or on the same page with another query string, starts fresh at the top, like a GET visit.

Override the visit options for an individual action when needed. For example, reset the page state to let a form read its new values from the props when it mounts.

::: code-group

```php [Laravel PHP]
Toast::make('Post saved')
    ->action(ToastAction::make('Revert')
        ->put(route('posts.revert', $post))
        ->preserveState(false)
    )
    ->flash();
```

```rust [Laravel Rust]
# use inertiaui_notifications::{Toast, ToastAction};
# let post = Record::default();
Toast::new("Post saved")
    .action(
        ToastAction::new("Revert")
            .put(format!("/posts/{}/revert", post.id))
            .preserve_state(false),
    )
    .flash()?;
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
# func _(r *web.Request, post models.Post) {
notifications.NewToast("Post saved").
	Action(notifications.NewAction("Revert").
		Put(fmt.Sprintf("/posts/%d/revert", post.ID)).
		PreserveState(false),
	).
	Flash(r)
# }
```

:::

Actions from the browser take the same options in their `visit` field, such as `visit: { preserveState: false }`.

## Actions in the Browser

An action from the browser may run an `onClick` callback. While a returned promise is pending, the button shows a spinner and the toast stays open. The request methods of Inertia's `useHttp` return such a promise:

<DocsExample>
    <LiveToastActionDemo />
</DocsExample>

::: code-group

```js [Vue]
import { useHttp } from '@inertiajs/vue3'
import { toast } from '@inertiaui/notifications-vue'

// In the component's setup, like other composables
const http = useHttp()

toast('Message archived', {
    action: {
        label: 'Undo',
        onClick: () => http.post(`/messages/${message.id}/restore`),
    },
})
```

```js [React]
import { useHttp } from '@inertiajs/react'
import { toast } from '@inertiaui/notifications-react'

// In the component, like other hooks
const http = useHttp()

toast('Message archived', {
    action: {
        label: 'Undo',
        onClick: () => http.post(`/messages/${message.id}/restore`),
    },
})
```

:::

The toast closes once the promise resolves, and stays open after it rejects, such as after a failed request. Actions also accept the fields of server actions: `href`, `method`, `data`, `visit`, `external`, `newTab`, `event`, `payload`, `keepOpen`, and `altText`.
