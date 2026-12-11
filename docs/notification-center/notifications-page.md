---
title: A Page With Every Notification
description: Show every notification on a page of its own with the NotificationList component and Inertia infinite scroll.
---

# A Page With Every Notification

The `NotificationList` component shows every notification on a page of its own. It loads them page by page with Inertia's [infinite scroll](https://inertiajs.com/docs/v3/data-props/infinite-scroll).

Load the signed-in user's notifications and return the page under the `notifications` scroll prop. The PHP route uses the `auth` middleware. The Rust `InboxPage<User>` extractor requires a signed-in user with an inbox route. On Laravel Go, `notifications.Page` returns the props, and the route uses the `auth.Authenticate` middleware.

::: code-group

```php [Laravel PHP]
use Inertia\Inertia;
use InertiaUI\Notifications\Inbox;

Route::get('/notifications', function () {
    return Inertia::render('Notifications', Inbox::page());
})->middleware('auth');
```

```rust [Laravel Rust]
use inertiaui_notifications::InboxPage;
use laravel::inertia;

async fn notifications(inbox: InboxPage<User>) -> inertia::Page {
    inertia::render("Notifications", inbox)
}

// Inside routing.web(|routes| { ... })
# builder.with_routing(|routing, _| { routing.web(|routes| {
routes.get("/notifications", notifications);
# }); });
```

```go [Laravel Go]
package routes

import (
	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/auth"
	"go.laravel.com/config"
	"go.laravel.com/inertia"
	"go.laravel.com/routing"
	"go.laravel.com/web"
)

func Web(route *routing.Router, cfg *config.Config) {
	route.Get("/notifications", func(r *web.Request) *web.Response {
		return inertia.Render("Notifications", notifications.Page(r))
	}).Middleware(auth.Authenticate{})
}
```

:::

The page helper reads the `filter`, `category` and `cursor` query parameters for you. It returns the selected filter and category alongside the `notifications` scroll prop. When a partial reload requests only other props, Inertia skips loading the list.

The filter is `'all'`, `'unread'`, `'snoozed'`, `'archived'`, or the key of a [custom tab](/notification-center/component#custom-tabs). A filter that does not exist lists every notification, and so do `'snoozed'` and `'archived'` while your application does not offer [snoozing or archiving](/notification-center/component#choosing-the-actions). To override the configured [page size](/notification-center/configuration) on this route, use `Inbox::page(perPage: 50)` or `inbox.per_page(50)`. On Laravel Go, pass `notifications.PerPage(50)` to `notifications.Page`.

Include other application props alongside the scroll data when the page needs them.

::: code-group

```php [Laravel PHP]
use Illuminate\Http\Request;

Route::get('/notifications', function (Request $request) {
    return Inertia::render('Notifications', [
        Inbox::page(),
        'team' => $request->user()->currentTeam,
    ]);
})->middleware('auth');
```

```rust [Laravel Rust]
# use inertiaui_notifications::InboxPage;
# use laravel::inertia;
use laravel::auth::Authenticated;

async fn notifications(user: Authenticated<User>, inbox: InboxPage<User>) -> inertia::Page {
    inertia::render("Notifications", inbox.props().with("team", user.current_team_id))
}
```

```go [Laravel Go]
# import (
# 	notifications "github.com/inertiaui/notifications/go"
# 	"go.laravel.com/auth"
# 	"go.laravel.com/inertia"
# 	"go.laravel.com/routing"
# 	"go.laravel.com/web"
#
# 	"app/models"
# )
#
# func _(route *routing.Router) {
route.Get("/notifications", func(r *web.Request) *web.Response {
	user := auth.User[models.User](r)

	props := notifications.Page(r)
	props["team"] = user.CurrentTeamID

	return inertia.Render("Notifications", props)
}).Middleware(auth.Authenticate{})
# }
```

:::

Then pass the name of the prop to the `NotificationList` component as `data`:

::: code-group

```vue [Vue]
<script setup>
import { NotificationList } from '@inertiaui/notifications-vue'
</script>

<template>
    <NotificationList data="notifications" />
</template>
```

```jsx [React]
import { NotificationList } from '@inertiaui/notifications-react'

export default function Notifications() {
    return <NotificationList data="notifications" />
}
```

:::

The list reads the filter and category from the same query parameters. Notifications that no longer match the filter, such as archived notifications on the **All** page, leave the list.

## Loading the Notifications Yourself

To provide scroll data from another handler, use `Inbox::scroll` in PHP or pass the page from `center.inbox.paginate` to the Rust adapter's `scroll`. On Laravel Go, call `notifications.Page` from that handler. It always lists the signed-in user's notifications, with the filter and category of the query string. Give the component the `filter` and `category` you used if they differ from the current query parameters.

## What the List Shows

The list offers what the panel offers, from the same [configuration](/notification-center/configuration). Above the notifications, it shows its tabs, with **Mark all as read** and the **More actions** menu on the same row, and the [category buttons](/notification-center/component#filtering-by-category) below them. The menu has **Archive all** and the [pause times](/notification-center/component#pausing-notifications). On narrow screens, **Mark all as read** and the menu move above the tabs. Both **Mark all as read** and **Archive all** only change the notifications of the list's category.

Users may [select notifications](/notification-center/component#selecting-notifications) with the checkbox over their avatar or the X key, and the selection bar stays at the bottom of the window while the page scrolls. A notification counts as seen once it has been in view on the page for a second. A notification that arrives while the user has scrolled down the page waits behind a **1 new** button, as it does in the panel.

The component accepts the following props:

| Prop | Default | Description |
| --- | --- | --- |
| `data` | | The name of the page prop that holds the notifications, such as `notifications`. Required. |
| `filter` | The URL's `filter` | The filter the prop was loaded with, or `'all'` without one. |
| `category` | The URL's `category` | The category the prop was loaded with, which keeps real-time notifications of other categories out. Pass `null` for every category. |
| `buffer` | `250` | How far from the end of the list, in pixels, the next page starts loading. |
| `manual` | `false` | Load the next page with a **Load more** button instead. |
| `preserveUrl` | `false` | Keep the URL instead of adding the cursor of each loaded page. |
| `maxCount` | `99` | The highest count the tabs and category buttons show. Higher counts show as "99+". |
| `labels`, `icons`, `iconResolver`, `classes`, `locale`, `group`, `snooze` | | The same as on the [`NotificationCenter`](/notification-center/component). |

The list has the [`item`, `empty`, `header`, and `tab` slots](/notification-center/custom-markup#custom-list-markup) in Vue, and the `renderItem`, `renderEmpty`, `renderHeader`, and `renderTab` props in React. Like the panel, it emits the `item-click` and `action` events (`onItemClick` and `onAction` in React), which you may [prevent](/notification-center/component#opening-the-panel-and-events).
