# Inertia Notifications for Laravel Rust

Toasts, a notification center, notification preferences, digests and Web Push for Laravel Rust apps built with Inertia.js, with the same Vue and React components as [Inertia Notifications for Laravel PHP](https://github.com/inertiaui/notifications).

The crate is in beta, so the command names its version:

```sh
cargo add inertiaui-notifications@0.2.0-beta.1
```

Read the [documentation](https://inertiaui.com/inertia-notifications/docs/installation) to configure the provider, the middleware and the frontend. The crate works with every `laravel-rust` 0.3 release.

The provider registers the package migrations, so `migrate` creates the notification tables on the application's default database connection, or on the one that `CenterConfig::connection` names, such as the central database of a multi-tenant application. The crate supports every driver of Laravel Rust: SQLite, PostgreSQL, MySQL and MariaDB.

## License

The MIT License (MIT). Please see the [license file](LICENSE.md) for more information.
