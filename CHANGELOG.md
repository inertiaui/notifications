# Changelog

All notable changes to `inertiaui/notifications` will be documented in this file.

## [Unreleased](https://github.com/inertiaui/notifications/compare/1.2.0...HEAD)

- Add per-user preference categories with `NotificationPreferences::categoriesUsing` in Laravel PHP, `InboxRoute::preference_categories` in Laravel Rust, and `Route.PreferenceCategories` in Laravel Go. Hide empty groups and ignore updates to hidden categories while preserving saved choices and delivery behavior.
- Add Laravel Rust support with the `inertiaui-notifications` crate. The Vue and React components work the same with either backend.
- Merge the `inertiaui-notifications-core` crate into `inertiaui-notifications`.
- Store the Laravel Rust notifications through Laravel Rust's database layer, on the application's default connection: SQLite, PostgreSQL, MySQL or MariaDB. The provider registers the package migrations, so `migrate` creates the tables. `Notifications::default()` replaces `Notifications::sqlite()`, and `NotificationCenter::new()` no longer takes a pool. The crate now needs Laravel Rust, so the `laravel` feature and the plain axum mode are gone.
- Replace the `inertia-notifications-push` executable with the `inertia-notifications:vapid`, `inertia-notifications:check-push`, `inertia-notifications:test-push` and `inertia-notifications:send-pushes` commands of the Laravel Rust provider.
- Add `Inbox::update`, `Inbox::update_for`, `Inbox::retract` and `Inbox::retract_for` to Laravel Rust, to update or retract the notifications with a key from anywhere in the app.
- Require Laravel Rust 0.7 for the `inertiaui-notifications` crate.
- Redact VAPID private keys, push endpoints, push tokens and device cookies in the `Debug` output of the Rust types.
- Mark the Rust error enums as `#[non_exhaustive]`, so a later release can add a variant without a breaking change.
- Run the Laravel Rust provider in tests that use `refresh_database`, which create the notification tables in each test's database.
- Add Laravel Go support with the `github.com/inertiaui/notifications/go` module, which requires Go 1.27 and works with Laravel Go 0.5, 0.6 and 0.7. Install it with `notifications.New[models.User]()` in the `Packages` of the application's options, and share `notifications.Shared` under `notifications.Prop` from the Inertia middleware. The Vue and React components work the same with every backend.
- Add toasts to Laravel Go with `notifications.NewToast`, `Success`, `Info`, `Warning`, `Error`, `Loading` and `NewAction`, flashed with `Flash`, or sent to a JSON endpoint's caller with `notifications.WithToasts`.
- Add the Laravel Go notification center: the `notifications.Message` of the inbox channel, `Decide` for mail and other channels, `Page`, `CountsOf`, `CountsIn`, `MarkAsRead`, `Find` with the methods of `Notification`, `Update`, `UpdateFor`, `Retract`, `RetractFor`, `Complete`, `CompleteFor`, `RevertResult`, `RevertResultFor`, `Mute`, `Unmute`, `Muted`, `Import` and `Announcement`. The package schedules the `inertia-notifications:unsnooze` and `inertia-notifications:prune` commands.
- Add Laravel Go notification preferences, with `notifications.PreferencesOf`, `UpdatePreferences`, `Pause` and `Resume`, and the `PreferencesChanged`, `Paused` and `Resumed` events.
- Add the `notificationstest` package for Laravel Go tests, with `FakeToasts` and assertions for the notification center.
- Add digests to Laravel Go. `notifications.Decide` returns `DecisionHeld` for the digest channels while a user receives a category hourly, daily or weekly, outside their notification hours and during a pause, and the scheduled `inertia-notifications:send-digests` command sends one digest per user and channel.
- Add Web Push to Laravel Go, with `Config.Push`, `Message.Push`, the push endpoints and service worker, the `inertia-notifications:vapid`, `check-push`, `test-push` and scheduled `send-pushes` commands, and `notificationstest.FakePush`.
- Add `notifications.FindByKey` to Laravel Go, which returns a user's notification by its `Key` or `Once` key, with the ID it keeps when a later notification replaces it.
- Give each Laravel Go send of a message without an `ID` its own UUID, so a job that sends several notifications to one user stores each of them. A message's `ID` must now be a UUID, and its `Collapse` and `UnlessReadWithin` whole seconds, which `Validate` checks.
- Leave a stored Laravel Go notification unchanged when `notifications.Import` brings in one with its key, and count each import as seen when it was sent, as Laravel PHP and Laravel Rust do.
- Send a Laravel Go waiting channel when the user turned off the notification center for the category, since no notification was stored to read.
- Include the announcements of the user's audiences in the counts that Laravel Go broadcasts, and drop the queued push of a Laravel Go user who was deleted.
- Keep every digit of the integers in a Laravel Go message's replacements and data, return a copy of the configured hours from `UserPreferences.NotificationHours`, and match a tab's data only by equality on PostgreSQL, MySQL and MariaDB, as on SQLite.
- Take a `context.Context` first in the Laravel Go `Digest.Messages` and `DigestMail.Build` methods, as the notifications and mailables of Laravel Go 0.5 do.

## [1.2.0](https://github.com/inertiaui/notifications/compare/1.1.2...1.2.0) - 2026-12-15

### What's Changed

* Ship the license with the Rust crate by @pascalbaljet in https://github.com/inertiaui/notifications/pull/22
* Bump serde_json to 1.0.157 by @pascalbaljet in https://github.com/inertiaui/notifications/pull/23
* Require Laravel Rust 0.3 by @pascalbaljet in https://github.com/inertiaui/notifications/pull/28
* Laravel Go support by @pascalbaljet in https://github.com/inertiaui/notifications/pull/24
* Bump the github-actions group across 1 directory with 4 updates by @dependabot[bot] in https://github.com/inertiaui/notifications/pull/29
* Bump the cargo group and keep the ring provider for Web Push by @dependabot[bot] in https://github.com/inertiaui/notifications/pull/30
* Laravel Go: digests and Web Push by @pascalbaljet in https://github.com/inertiaui/notifications/pull/25
* Release inertiaui-notifications 0.2.0-beta.1 by @pascalbaljet in https://github.com/inertiaui/notifications/pull/32
* Release the Laravel Go module from the Release workflow by @pascalbaljet in https://github.com/inertiaui/notifications/pull/33
* Wait for the module proxy to serve a new Laravel Go version by @pascalbaljet in https://github.com/inertiaui/notifications/pull/34
* Find a Laravel Go notification by its key by @pascalbaljet in https://github.com/inertiaui/notifications/pull/35
* Fix Laravel Go delivery IDs, imports, broadcast counts and pushes by @pascalbaljet in https://github.com/inertiaui/notifications/pull/36
* Give the docs introduction a search title by @pascalbaljet in https://github.com/inertiaui/notifications/pull/37
* Keep the docs root out of the sitemap by @pascalbaljet in https://github.com/inertiaui/notifications/pull/38
* Update the docs theme by @pascalbaljet in https://github.com/inertiaui/notifications/pull/39
* Update the docs theme by @pascalbaljet in https://github.com/inertiaui/notifications/pull/41
* Add a database connection option for the package's tables by @pascalbaljet in https://github.com/inertiaui/notifications/pull/42

**Full Changelog**: https://github.com/inertiaui/notifications/compare/1.1.2...1.2.0

## [1.1.2](https://github.com/inertiaui/notifications/compare/1.1.1...1.1.2) - 2026-12-07

### What's Changed

* Tidy the changelog after 1.1.1 by @pascalbaljet in https://github.com/inertiaui/notifications/pull/19
* Release from a GitHub Actions workflow by @pascalbaljet in https://github.com/inertiaui/notifications/pull/20

**Full Changelog**: https://github.com/inertiaui/notifications/compare/1.1.1...1.1.2

## [1.1.1](https://github.com/inertiaui/notifications/compare/1.1.0...1.1.1) - 2026-12-06

- Swipe toasts away with `createSwipeDismiss` from `@inertiaui/vanilla`, which the Vue and React packages now need at 1.15 or newer. A drag that moves more up or down than sideways stays a scroll, a second finger ends the swipe, and a toast flicked back toward where it started stays open.
- Keep the notification panel visible while it holds focus when the page scrolls the bell out of view, so focus no longer moves to the page.
- Keep the visually hidden labels of `NotificationPreferences` inside the component, so they no longer stretch a page that scrolls in its own container past its end.
- Stop retrying the tab election's Web Lock on a page in the back/forward cache, which froze the next page when `desktopNotifications` or `sound` was on.

## [1.1.0](https://github.com/inertiaui/notifications/compare/1.0.3...1.1.0) - 2026-11-30

- Add `InboxMessage::key()`. A later notification with the same key, also of another class, replaces the stored one: it keeps its UUID, shows the new message, and comes back at the top as unread. `once()` remains optional next to `key()`, and keyed notifications need no new migration.
- Find keyed notifications in `Inbox::update`, `Inbox::complete` and `Inbox::retract`.
- Stop sending the waiting channels, held digest mail and delayed push of a notification that a later one with its key replaced.

## [1.0.3](https://github.com/inertiaui/notifications/compare/1.0.2...1.0.3) - 2026-11-24

- Support the React `Toaster` and `useToasts` outside Inertia's `App`, such as in the `withApp` option where the React starter kit renders sonner's `Toaster`. Before, `usePage()` threw there.
- Offer to add the package to `boost.json` and run `boost:update` in `inertia-notifications:install`, and print the steps for the Laravel Vue and React starter kits once it detects one.

## [1.0.2](https://github.com/inertiaui/notifications/compare/1.0.1...1.0.2) - 2026-11-24

- Keep the page's state and scroll position when a POST, PUT, PATCH or DELETE action of a toast or notification redirects back to the current page, such as an Undo. Explicit `preserveState()` and `preserveScroll()` options still win.

## [1.0.1](https://github.com/inertiaui/notifications/compare/1.0.0...1.0.1) - 2026-11-24

- No changes to the package.

## 1.0.0 - 2026-11-24

Initial release: toasts, a notification center, notification preferences, digests, and web push for Laravel + Inertia.js, with Vue (`@inertiaui/notifications-vue`) and React (`@inertiaui/notifications-react`) components.
