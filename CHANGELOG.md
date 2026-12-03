# Changelog

All notable changes to `inertiaui/notifications` will be documented in this file.

## Unreleased

- Add Laravel Rust support with the `inertiaui-notifications` and `inertiaui-notifications-core` crates. The Vue and React components work the same with either backend.
- Support every `laravel-rust` 0.1 release from 0.1.0, so the crates install next to packages that pin an earlier 0.1 version, such as Spatie's.
- Redact VAPID private keys, push endpoints, push tokens and device cookies in the `Debug` output of the Rust types.
- Mark the Rust error enums as `#[non_exhaustive]`, so a later release can add a variant without a breaking change.
- Start a savepoint instead of `BEGIN IMMEDIATE` on a connection that is already in a transaction, so the Laravel Rust provider boots in tests that use `refresh_database`.
- Stop retrying the tab election's Web Lock on a page in the back/forward cache, which froze the next page when `desktopNotifications` or `sound` was on.

## 1.0.0

Initial release: toasts, a notification center, notification preferences, digests, and web push for Laravel + Inertia.js, with Vue (`@inertiaui/notifications-vue`) and React (`@inertiaui/notifications-react`) components.
