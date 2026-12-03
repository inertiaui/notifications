# Inertia Notifications for Laravel Rust

Toasts, a notification center, notification preferences, digests and Web Push for Laravel Rust apps built with Inertia.js, with the same Vue and React components as [Inertia Notifications for Laravel PHP](https://github.com/inertiaui/notifications).

The crate is in beta, so the command names its version:

```sh
cargo add inertiaui-notifications@0.1.0-beta.2
```

Read the [documentation](https://inertiaui.com/inertia-notifications/docs/installation) to configure the provider, the middleware and the frontend. The crate works with every `laravel-rust` 0.1 release.

The crate stores notifications in SQLite by default. To store them in PostgreSQL, enable the `database-postgres` feature and register `Notifications::postgres()`:

```sh
cargo add inertiaui-notifications@0.1.0-beta.2 --features database-postgres
```

## Without Laravel

The default `laravel` feature registers the Laravel service provider, the Inertia middleware and the inbox notification channel. To serve the notification center from a plain axum app, turn off the default features:

```sh
cargo add inertiaui-notifications@0.1.0-beta.2 --no-default-features
```

Create the center with `NotificationCenter::new(pool)` on a `SqlitePool`, or on a `PgPool` with the `database-postgres` feature, call its `migrate` method, and merge `router(center.clone())` into your app. The routes live under `/_inertia-notifications` by default. Insert the signed-in user's `Recipient` into the request extensions after authentication, and use your app's session and CSRF middleware. The public push worker loads before login.

Share `center.shared_prop(&recipient, NotificationCenter::device_cookie(headers)).await?` as an always prop on authenticated Inertia pages, including partial reloads, and share JSON `null` for guests.

## License

The MIT License (MIT). Please see the [license file](https://github.com/inertiaui/notifications/blob/main/LICENSE.md) for more information.
