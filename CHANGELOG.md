# Changelog

All notable changes to `inertiaui/notifications` will be documented in this file.

## 1.1.1 - 2026-12-06

### What's Changed

* Harden the Laravel Rust crates by @pascalbaljet in https://github.com/inertiaui/notifications/pull/9
* Make the Laravel Rust crates publishable as 0.1.0-beta.1 by @pascalbaljet in https://github.com/inertiaui/notifications/pull/11
* Merge the Rust crates into one, add keyed Inbox updates, and browser-test the Rust demo by @pascalbaljet in https://github.com/inertiaui/notifications/pull/12
* Keep the preferences' hidden labels inside the component by @pascalbaljet in https://github.com/inertiaui/notifications/pull/14
* Store Laravel Rust notifications through Laravel Rust's database layer by @pascalbaljet in https://github.com/inertiaui/notifications/pull/15
* Swipe toasts with createSwipeDismiss from @inertiaui/vanilla by @pascalbaljet in https://github.com/inertiaui/notifications/pull/17
* Install PHP from the Sury repository for the running Debian release by @pascalbaljet in https://github.com/inertiaui/notifications/pull/16
* Bump the cargo group across 2 directories with 4 updates by @dependabot[bot] in https://github.com/inertiaui/notifications/pull/10
* Bump the github-actions group across 1 directory with 2 updates by @dependabot[bot] in https://github.com/inertiaui/notifications/pull/4
* Fix the flaky Echo ordering browser test by @pascalbaljet in https://github.com/inertiaui/notifications/pull/18

### New Contributors

* @dependabot[bot] made their first contribution in https://github.com/inertiaui/notifications/pull/10

**Full Changelog**: https://github.com/inertiaui/notifications/compare/1.1.0...1.1.1

## Unreleased

- Add Laravel Rust support with the `inertiaui-notifications` crate. The Vue and React components work the same with either backend.
- Merge the `inertiaui-notifications-core` crate into `inertiaui-notifications`.
- Store the Laravel Rust notifications through Laravel Rust's database layer, on the application's default connection: SQLite, PostgreSQL, MySQL or MariaDB. The provider registers the package migrations, so `migrate` creates the tables. `Notifications::default()` replaces `Notifications::sqlite()`, and `NotificationCenter::new()` no longer takes a pool. The crate now needs Laravel Rust, so the `laravel` feature and the plain axum mode are gone.
- Replace the `inertia-notifications-push` executable with the `inertia-notifications:vapid`, `inertia-notifications:check-push`, `inertia-notifications:test-push` and `inertia-notifications:send-pushes` commands of the Laravel Rust provider.
- Add `Inbox::update`, `Inbox::update_for`, `Inbox::retract` and `Inbox::retract_for` to Laravel Rust, to update or retract the notifications with a key from anywhere in the app.
- Support every `laravel-rust` 0.1 release from 0.1.0, so the crate installs next to packages that pin an earlier 0.1 version, such as Spatie's.
- Redact VAPID private keys, push endpoints, push tokens and device cookies in the `Debug` output of the Rust types.
- Mark the Rust error enums as `#[non_exhaustive]`, so a later release can add a variant without a breaking change.
- Run the Laravel Rust provider in tests that use `refresh_database`, which create the notification tables in each test's database.
- Keep the visually hidden labels of `NotificationPreferences` inside the component, so they no longer stretch a page that scrolls in its own container past its end.
- Stop retrying the tab election's Web Lock on a page in the back/forward cache, which froze the next page when `desktopNotifications` or `sound` was on.
- Swipe toasts away with `createSwipeDismiss` from `@inertiaui/vanilla`, which the Vue and React packages now need at 1.15 or newer. A drag that moves more up or down than sideways stays a scroll, a second finger ends the swipe, and a toast flicked back toward where it started stays open.
- Keep the notification panel visible while it holds focus when the page scrolls the bell out of view, so focus no longer moves to the page.

## 1.0.0

Initial release: toasts, a notification center, notification preferences, digests, and web push for Laravel + Inertia.js, with Vue (`@inertiaui/notifications-vue`) and React (`@inertiaui/notifications-react`) components.
