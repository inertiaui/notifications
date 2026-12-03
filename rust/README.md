# Inertia Notifications for Laravel Rust

This crate supplies the Rust backend for the Vue and React packages in this monorepo. It implements toast flash data and response headers, an authenticated JSON notification center, announcements, preferences, notification hours, digests and Web Push. The server reads and writes its own SQLite tables. An application can use the same SQLite database or supply a dedicated notification database alongside its primary database.

## Laravel integration

The companion crate registers the notification center as a Laravel service provider, exposes an inbox delivery channel, and connects Inertia flash data, always-shared props, cursor pagination and private broadcasts. The example uses session authentication and the application's web middleware for state-changing requests. It depends on the published `laravel-rust` crate and shares Laravel’s Inertia adapter. [Laravel adapter](laravel/) and [example](examples/laravel/)

1. Register `Notifications::<User>::sqlite()` to use Laravel’s default SQLite connection. For a registered `SqlitePool` use `Notifications::default()`, or supply a prepared `NotificationCenter` with `Notifications::new(center)`. The provider creates the notification tables at boot.
2. Implement `Receives<Inbox>` on the authenticated model. Return `Some(InboxRoute::for_model(self))` for the model’s own inbox. The route can also carry verified team context, announcement audiences, locale and a translator.
3. Wrap the app’s Inertia middleware with `inertiaui_notifications::middleware::<User>(HandleInertiaRequests)`. It shares the inbox on visits and delivers flashed toasts. Mount the Vue or React components as described in [frontend setup](../docs/installation.md).
4. Build an `InboxDelivery::new(kind, message)` in a notification’s `#[via(Inbox)]` method. Laravel queues the prepared delivery, including the UUID used on retry. For the full-page inbox, pass an `InboxPage<User>` handler argument directly to `inertia::render`. [Example application](examples/laravel/src/main.rs)

## Publishing an announcement

Publish a message to everyone or select an audience supplied by the user’s inbox route. The builder uses the running application's notification center when you call `publish`.

```rust
use inertiaui_notifications::Announcement;

async fn announce_maintenance() -> laravel::Result<String> {
    Announcement::new("Scheduled maintenance on Sunday")
        .body("The app is read-only from 02:00 to 03:00 UTC.")
        .audience("staff")
        .publish().await
}
```

For translated or reusable content, pass an `InboxMessage` to `Announcement::from(message)`. For an explicitly supplied center, use the core announcement type with `center.publish_announcement(&announcement).await?`. [Announcements guide](../docs/notification-center/announcements.md)

## Sending and reading notifications

```rust
use inertiaui_notifications_core::{InboxMessage, NotificationCenter, Recipient};

async fn invoice_paid(center: &NotificationCenter, user: &Recipient)
    -> Result<(), inertiaui_notifications_core::CenterError>
{
    let message = InboxMessage::new("Invoice paid")
        .category("billing")
        .group("invoice-7")
        .url("/invoices/7")
        .toast("success");
    center.notify(user, "InvoicePaid", &message).await?;
    Ok(())
}
```

`notify` generates a UUID. Use `deliver(user, &id, kind, &message)` to supply a stable delivery UUID yourself. Message builders support actors, translations, action results, per-recipient keys, collapsing and push. The store exposes import, mutation, retraction, pruning and due-snooze operations. Announcements store one message and keep each recipient's read, snooze, archive and dismissal state separately.

For a Laravel model implementing `Receives<Inbox>`, call `inertiaui_notifications::Inbox::counts(&user).await?`. The result has `unread` and `unseen` fields. With an explicit center and recipient, use `center.counts_for(user).await?`. [Reading and changing notifications](../docs/notification-center/reading-and-changing.md)

For direct Axum integration, construct `NotificationCenter::new(pool)`, set its configuration, call `migrate().await`, and merge `router(center.clone())` into the web application. Its default prefix is `/_inertia-notifications`. Insert the trusted `Recipient` into request extensions after authentication, and use the application's session and CSRF middleware. The public push worker can be fetched before login. JSON requests from the bundled JavaScript clients use `Content-Type: application/json`.

For team-prefixed URLs, mount `router_at(center, "/teams/{team}/notifications")` and call `shared_prop_at` with the signed-in user's resolved inbox URL. The worker and push-open links keep the application-wide prefix across team switches.

The Inertia shared prop is available as `center.shared_prop(&user, NotificationCenter::device_cookie(headers)).await?`. Share it as an always prop for authenticated pages, including partial reloads. Share JSON null for guests. A host that enables broadcasting supplies a private-channel publisher via `with_broadcaster` and authorizes each subscription against the signed-in recipient.

## Delivery and background work

- **Preferences and digests.** Configure categories, channels, groups, pause presets and notification hours on `center.config.preferences`. Call `delivery_decision` when an external channel is about to send. A held notification is persisted for digest delivery. Use `InboxMessage::read_delay` to schedule a channel that waits for the recipient to read a notification. Run `center.digests.send_due` periodically with the application's configured transport. The local example renders text and HTML into a SQLite outbox and deduplicates retries. [Digest example](examples/digests.rs)
- **Web Push.** Set `center.config.origin` to the public application URL and use `with_push` with VAPID credentials and a stable 32-byte cookie-signing secret shared by application instances. Forward the `Set-Cookie` returned by `device_on_auth_change` on login and logout. Run `deliver_due` or the push command below to drain the queue. Dispatch rechecks the inbox row before sending a delayed push.
- **Snoozes and retention.** Schedule `center.unsnooze_due(now)` or the Laravel command `inertia-notifications:unsnooze` to return personal notifications to the top of the inbox. Call `inbox.prune(now, Some(cutoff))` with Unix seconds to remove old items. Pass `None` to prune expired announcements alone.

Run these from this directory. For the push commands, use the database of a [push-enabled application](../docs/notification-center/web-push.md) after its provider has booted and created the device tables. Set `DATABASE_URL`, `VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY` and `VAPID_SUBJECT`. Diagnostics also read `APP_URL`. The CLI help describes the optional settings. The VAPID command prints the generated key pair to the terminal.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --example digests -- notifications.sqlite outbox.sqlite --demo
cargo run --bin inertia-notifications-push -- --help
cargo run --bin inertia-notifications-push -- check-push
cargo run --bin inertia-notifications-push -- drain 100
```

The Rust tests exercise the JSON router, SQLite persistence, session and header delivery, isolation between recipients, concurrent retries, and push encryption. Several tests read the PHP/JavaScript fixtures directly from this monorepo. Run the existing frontend suite from the repository root with `pnpm test:unit`.
