# Inertia Notifications for Laravel Rust

This example uses Laravel's session guard, a SQLite-backed user model, and the Vue notification components. It uses the `inertiaui-notifications` crate from `rust/`. The adapter depends on the published `laravel-rust` crate, the same framework used by the [official application starter](https://github.com/laravel/rust).

## Run the demo

From the notifications monorepo root, with the workspace JavaScript dependencies installed, build the browser entry. It uses the Vue package bundle in `vue/dist`. Run `pnpm run build:vue` first if you changed the Vue package.

```sh
node rust/examples/laravel/frontend/build.mjs
cd rust/examples/laravel
export APP_ENV=local APP_URL=http://127.0.0.1:8000 QUEUE_CONNECTION=sync
cargo run --features demo -- key:generate
cargo run --features demo -- migrate
cargo run --features demo -- serve --host 127.0.0.1 --port 8000
```

Generate the key once. Laravel stores it in the local `.env`. The user migration and notification center share `notifications-demo.sqlite` by default. Set `DATABASE_URL` to choose another SQLite file. The `migrate` command runs the package migrations together with the demo's. With the public Cargo dependencies cached, add `--offline` to build without a network connection.

Open [the demo](http://127.0.0.1:8000), create an account, and send a notification. The redirect shows the toast and opens the full inbox. **Flash a toast and reload** calls `Toast::success("Welcome back").flash()?` before a redirect, so the next full page load shows the toast. Under notification preferences, turn off **Updates** to suppress subsequent demo deliveries. Laravel serves the built JavaScript and CSS from `public/build/`. The frontend resolves the Inertia components `Home` and `Notifications`.

From this directory, run the session, delivery, flash, scroll, and push-worker integration tests. After building the frontend, include the static asset check as well.

```sh
cargo test --features demo
cargo test --features demo -- --include-ignored
```

The browser tests sign up, send a notification, and use the toasts, the bell, and the preferences in Chromium. From the monorepo root, after building the frontend, run them with Playwright. It starts the demo on port 8123 with a fresh database.

```sh
pnpm exec playwright install chromium
pnpm exec playwright test -c rust/examples/laravel/browser
```

The example schedules `inertia-notifications:unsnooze` every minute. Run `schedule:work` in a separate terminal for local scheduling. To process the currently due snoozes once, run the command below.

```sh
cargo run --features demo -- inertia-notifications:unsnooze
```

## Use the adapter in another application

Add the notifications crate to your application. It is in beta, so the command names its version.

```sh
cargo add inertiaui-notifications@0.1.0-beta.3
```

Cargo resolves a single `laravel-rust` framework for the application and the notifications crate. The crate supports every 0.1 release, so it installs next to crates that pin `laravel-rust` to 0.1.0. It stores the notifications on the application's default database connection, with the driver the application enables on `laravel-rust`: SQLite, PostgreSQL, MySQL or MariaDB. Enable this demo's `demo` feature to run its binary.

1. Implement `Receives<Inbox>` for the authenticated user. Return `Some(InboxRoute::for_model(self))` for its inbox. Derive tenant context, audience memberships, locale and private channel from trusted application data.
2. Add `Notifications::<User>::default()` to the application's providers and run `migrate`, which creates the notification tables. To supply a center with push credentials use `Notifications::new(center)`. Both forms apply configuration from `config.section_mut::<CenterConfig>()` and install the Laravel broadcaster.
3. Wrap `HandleInertiaRequests` with `inertiaui_notifications::middleware::<User>` in the web middleware group. The wrapper shares the inbox, including on partial reloads, and preserves app-defined props. Guests receive a null inbox prop. The lower-level `inertia_with_toasts` wrapper and `shared_inbox` helper are available for custom prop names.
4. Send through `notification::to(&user).send(notification).await?`. Build the inbox message with `InboxDelivery::new(kind, message)`. Its UUID travels with the queued payload across job retries. For independently dispatched copies of the same event, use `InboxDelivery::with_id` with the same UUID. A synchronous inbox delivery can toast its recipient's active request. For a standalone toast call `Toast::success("Saved").flash()?`.
5. The provider installs authenticated JSON endpoints and a public Web Push worker route. After a successful login or logout, pass the response through `PushDevice::after_login` or `PushDevice::after_logout` to reconcile the current browser's subscription.
6. In a full-page inbox handler, accept `inbox: InboxPage<User>` and return `inertia::render("Notifications", inbox)`. The extractor reads the signed-in user and the query parameters. The scroll prop includes previous and next cursors and loads only when requested.
7. For live updates, enable the center's broadcast flags and configure Laravel's broadcast connection. Register your private inbox pattern in the application's existing `routing.channels` closure with `authorize_inbox::<User>`. The helper checks the requested channel against the authenticated user's resolved channel. The demo uses the model's morph name and ID. If enabling announcements, authorize the separate private `ANNOUNCEMENTS_CHANNEL` for the intended subscribers. Laravel queues the core's committed broadcasts and honors its excluded socket ID. The demo also polls for updates.

The provider registers the unsnooze command for consuming applications. The built-in command uses the center's standard recipient channels. Applications with custom per-user channel or translation resolution can call `center.unsnooze_due_with` with their resolver from their own scheduled command.
