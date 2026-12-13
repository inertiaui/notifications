<!-- Generated from docs/introduction.md with `pnpm docs:guide`. Edit the docs instead. -->

# Introduction

[Inertia Notifications](https://inertiaui.com/inertia-notifications) adds toasts, an inbox, and notification preferences to [Inertia.js](https://inertiajs.com) applications. Flash a toast or send a notification from Laravel PHP, Laravel Rust or Laravel Go, and display it with Vue or React. The package is part of [Inertia UI](https://inertiaui.com).

- [Toasts flashed from Laravel](toasts-flashing-from-laravel.md) with `Toast`, which use Inertia flash data, so they never show again when the user navigates back
- [Toasts from Vue or React](toasts-browser-toasts.md) with `toast`, including promises and Inertia visits
- [Actions](toasts-actions.md) that visit a URL, send a request, dispatch a browser event, or run a callback
- [Descriptions, durations, progress bars, images, icons, positions](toasts-options.md), and IDs that replace an open toast
- Toasts from [JSON endpoints](toasts-json-endpoints.md), [error toasts](toasts-configuration.md#error-toasts) for failed requests, and a guide to [moving the toasts of the Laravel starter kits](toasts-flashing-from-laravel.md#starter-kit-toasts)
- [Custom toast types](toasts-custom-toasts.md), and toasts that stay usable [above modal dialogs](toasts-toaster.md#modal-dialogs)
- A [notification center](notification-center-setup.md) with a bell, an unread count, and a panel, fed by Laravel notifications through the `inbox` channel
- [Tabs, category filters, grouping, snoozing, muting, deleting, selecting](notification-center-component.md), and keyboard shortcuts in the panel
- A [notifications page](notification-center-notifications-page.md) with Inertia infinite scroll
- [Real-time updates](notification-center-real-time-updates.md) with Laravel Echo, or polling
- [Announcements](notification-center-announcements.md) to every user, including users who sign up later
- [Collapsing](notification-center-sending-notifications.md) the notifications about one thing, and [updating or retracting](notification-center-reading-and-changing.md) sent notifications
- [Desktop notifications, a sound](notification-center-browser-alerts.md), and unread counts in the tab title and on the app icon
- [Web push](notification-center-web-push.md) to phones and closed browsers, without extra packages, with commands that set it up and check it
- Notifications for each [team or tenant](notification-center-teams-and-tenants.md)
- [Notification preferences](preferences-setup.md) for each category and channel, saved as users change them
- [Hourly, daily, or weekly digest emails](preferences-digests.md) in the timezone of each user
- [Notification hours](preferences-notification-hours.md) for each day of the week, and [pausing](preferences-pausing.md) notifications until a time the user chooses
- [Translations](translations.md), [Tailwind CSS v4 theme tokens](styling.md), dark mode, custom markup, and keyboard and screen reader support
- Test helpers for [toasts](toasts-testing.md), the [notification center](notification-center-testing.md), and [preferences](preferences-testing.md)
- The same features in Vue and React

## Quick Example

After saving a profile, flash a toast and redirect back. The `Toaster` component shows it after the next Inertia response:

**Laravel PHP**

```php
use InertiaUI\Notifications\Toast;

// After the profile has been saved:
Toast::success('Profile saved')
    ->description('Your changes are live.')
    ->flash();

return back();
```

**Laravel Rust**

```rust
use inertiaui_notifications::Toast;
use laravel::http::Redirect;

// After the profile has been saved:
Toast::success("Profile saved")
    .description("Your changes are live.")
    .flash()?;

Ok(Redirect::back())
```

```go
// Laravel Go
package users

import (
	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/web"
)

func Update(r *web.Request) *web.Response {
	// After the profile has been saved:
	notifications.Success("Profile saved").
		Description("Your changes are live.").
		Flash(r)

	return web.Back()
}
```

The notification center keeps Laravel notifications for users to read later. Its `NotificationCenter` component shows them in a panel under a bell that counts new notifications. Define `InvoicePaid` with the [inbox channel](notification-center-sending-notifications.md), then send it to the invoice owner.

**Laravel PHP**

```php
$owner->notify(new InvoicePaid($invoice));
```

**Laravel Rust**

```rust
use laravel::notification;

notification::to(&owner)
    .send(InvoicePaid {
        invoice_id: invoice.id,
        number: invoice.number,
    })
    .await?;
```

```go
// Laravel Go
err := notification.Send(r, notifications.InvoicePaid{Invoice: invoice}, &owner)
```

## Getting Started

| Application | Package |
| --- | --- |
| Laravel PHP | `inertiaui/notifications` (Composer) |
| Laravel Rust | Inertia Notifications for Laravel Rust (`inertiaui-notifications` via Cargo) |
| Laravel Go | Inertia Notifications for Laravel Go (`github.com/inertiaui/notifications/go` via `go get`) |
| Vue 3 | `@inertiaui/notifications-vue` |
| React 19 | `@inertiaui/notifications-react` |

See [requirements](requirements.md) and [installation](installation.md) to get started. [Backend differences](backend-differences.md) lists storage options, delivery hooks and background workers.

In the Laravel Rust examples, `center` is the application's `NotificationCenter`, `recipient` is the signed-in user's `Recipient`, and `user` is the signed-in `User` model. Configuration examples run in the application builder's `with_config` callback, where `config` is the application's configuration. Examples that use `?` belong in a function that returns `laravel::Result`.

In the Laravel Go examples, `r` is the handler's `*web.Request`, and `user` is the signed-in `models.User`. Functions that take a `context.Context` accept `r`, and a job or a command passes its own `ctx` instead. Configuration examples run in the function that you pass to `notifications.New`, where `cfg` is the `*notifications.Config`.

## License and Community

Inertia Notifications uses the MIT license. To support development, you may [sponsor the project](https://github.com/sponsors/pascalbaljet).

## Other Inertia UI Packages

Inertia UI is built and maintained by [Pascal Baljet](https://pascalbaljet.dev). Its other packages work with the same stack:

- [Inertia Forms](https://inertiaui.com/inertia-forms) defines forms in PHP and renders them with one Vue or React component, with validation, file uploads, conditional fields, and multi-step flows. It's a commercial package.
- [Inertia Table](https://inertiaui.com/inertia-table) turns one PHP class into a data table with sorting, filtering, exports, saved views, and bulk actions, also across relationships. It's a commercial package.
- [Inertia Modal](https://inertiaui.com/inertia-modal/docs/introduction) turns any Laravel route into a modal or slideover with one component, including nested modals. It's free and open source.

Every Inertia UI package builds on [Inertia UI Vanilla](https://github.com/inertiaui/vanilla), our own lightweight library for dialogs, focus management, keyboard navigation, and positioning. The Vue and React packages have no dependencies on UI libraries such as Headless UI, Radix, Reka UI, or Floating UI, so both behave the same way, and a fix in Vanilla reaches every package at once. The PHP packages require nothing besides Laravel, Inertia, and other Inertia UI packages, and integrations such as Laravel Excel and Spatie Media Library stay optional.
