---
title: Installation
description: Install the Laravel PHP package or Laravel Rust provider, then configure the shared Vue or React package, Tailwind CSS and the Toaster.
---

# Installation

## Install the Backend {#install-the-composer-package}

Install Inertia Notifications with your application's package manager. The Laravel Rust crate is in beta, so the Cargo command names its version.

::: code-group

```bash [Laravel PHP]
composer require inertiaui/notifications
```

```bash [Laravel Rust]
cargo add inertiaui-notifications@0.1.0-beta.2
```

:::

Inertia Notifications for Laravel Rust uses the published `laravel-rust` crate. Keep the framework dependency supplied by the [official application starter](https://github.com/laravel/rust). The crate works with every `laravel-rust` 0.1 release.

The crate stores notifications in SQLite by default. To store them in PostgreSQL, enable the `database-postgres` feature:

```bash
cargo add inertiaui-notifications@0.1.0-beta.2 --features database-postgres
```

## Configure the Backend {#run-the-install-command}

The PHP installer publishes configuration and migrations. On Laravel Rust, the provider uses the application's existing SQLite or PostgreSQL connection. Register it and wrap the app's Inertia middleware in the web group.

::: code-group

```bash [Laravel PHP]
php artisan inertia-notifications:install
```

```rust [Laravel Rust]
use inertiaui_notifications::{self as notifications, Notifications};
use laravel::{Application, model::Users};

Application::configure()
    .with_auth(|auth, _| {
        auth.session::<Users<User>>();
    })
    .with_providers(|providers| {
        providers.add(Notifications::<User>::sqlite());
    })
    .with_middleware(|middleware, _| {
        middleware.web(|web| {
            web.append(notifications::middleware::<User>(HandleInertiaRequests));
        });
    })
```

:::

The PHP command skips files you already published and prints the frontend setup steps. For a PHP starter kit, it also explains how to [move existing toasts](/toasts/flashing-from-laravel#starter-kit-toasts).

Use your existing session guard when your application already has one. The example uses Laravel’s Eloquent `Users<User>` provider. Implement `Receives<Inbox>` as shown in [notification center setup](/notification-center/setup). The notifications middleware wraps `HandleInertiaRequests` once to share the inbox count and deliver toasts. The Laravel Rust starter uses PostgreSQL by default, so register `Notifications::<User>::postgres()` there instead. You may also register a separate `SqlitePool` for notifications with `Notifications::<User>::default()`, or pass a prepared center to `Notifications::<User>::new(center)`.

### Laravel Boost (Laravel PHP)

Laravel Boost discovers guidelines and skills from the packages in `boost.json`. The interactive installer offers to add `inertiaui/notifications` and update Boost. For a non-interactive installation, add `"inertiaui/notifications"` to the `packages` array in `boost.json` and run the update command.

```bash
php artisan boost:update
```

## Install the Frontend Package

Vue and React use the same packages with Laravel PHP and Laravel Rust.

### Installing From npm

Install the client for your frontend framework. Match its version to the backend release or local checkout.

::: code-group

```bash [Vue]
npm install @inertiaui/notifications-vue
```

```bash [React]
npm install @inertiaui/notifications-react
```

:::

### Installing From a Local Package

The Composer distribution includes both clients under `vendor/inertiaui/notifications`. In a local monorepo checkout, use the path to its `vue` or `react` directory in the same commands.

::: code-group

```bash [Vue (npm)]
npm install vendor/inertiaui/notifications/vue
```

```bash [Vue (pnpm)]
pnpm add file:vendor/inertiaui/notifications/vue
```

```bash [React (npm)]
npm install vendor/inertiaui/notifications/react
```

```bash [React (pnpm)]
pnpm add file:vendor/inertiaui/notifications/react
```

:::

> [!INFO] pnpm users
> The package depends on `@inertiaui/vanilla` and `tailwind-merge`. pnpm installs the dependencies of a local directory only with the `file:` protocol, so use `pnpm add file:` instead of a plain `pnpm install`. The install command prints the pnpm command once it finds a `pnpm-lock.yaml` file.

## Tailwind CSS

Import the package's theme after Tailwind in your `resources/css/app.css` file, then add the package's source files to Tailwind's sources. The components need the theme for their colors and the stack layout of the toasts:

::: code-group

```css [Vue]
@import 'tailwindcss';
@import '@inertiaui/notifications-vue/theme.css';

@source '../../node_modules/@inertiaui/notifications-vue/dist';
```

```css [React]
@import 'tailwindcss';
@import '@inertiaui/notifications-react/theme.css';

@source '../../node_modules/@inertiaui/notifications-react/dist';
```

:::

With a local package, keep the imports and point `@source` at the copy you installed. For a Composer installation:

::: code-group

```css [Vue]
@source '../../vendor/inertiaui/notifications/vue/src/**/*.{ts,vue}';
```

```css [React]
@source '../../vendor/inertiaui/notifications/react/src/**/*.{ts,tsx}';
```

:::

See [Styling](/styling) to change the colors, spacing, and markup. In an application built on a Laravel starter kit, you may also import `shadcn.css` to use the kit's colors, as described in [Laravel Starter Kits](/styling#laravel-starter-kits).

## Start Listening for Toasts

Call `initNotifications` in your frontend entry point, before `createInertiaApp`. It listens for toasts in every Inertia response, so a toast flashed on a page without a Toaster still shows on the next page that has one:

::: code-group

```js [Vue]
import { createInertiaApp } from '@inertiajs/vue3'
import { initNotifications } from '@inertiaui/notifications-vue'

initNotifications()

createInertiaApp({
    // ...
})
```

```js [React]
import { createInertiaApp } from '@inertiajs/react'
import { initNotifications } from '@inertiaui/notifications-react'

initNotifications()

createInertiaApp({
    // ...
})
```

:::

You may pass options to `initNotifications`, such as durations, the limit, and error toasts, as [Configuring Toasts](/toasts/configuration) describes.

## Render the Toaster

Render one `Toaster` inside the Inertia app. Put it in a [persistent layout](https://inertiajs.com/docs/v3/the-basics/layouts), so it stays mounted while the user navigates:

::: code-group

```vue [Vue]
<script setup>
import { Toaster } from '@inertiaui/notifications-vue'
</script>

<template>
    <slot />
    <Toaster />
</template>
```

```jsx [React]
import { Toaster } from '@inertiaui/notifications-react'

export default function Layout({ children }) {
    return (
        <>
            {children}
            <Toaster />
        </>
    )
}
```

:::

In React, you may also render the `Toaster` next to the app in the `withApp` option of `createInertiaApp`, where the Laravel React starter kit renders its sonner `Toaster`:

```jsx
createInertiaApp({
    withApp(app) {
        return (
            <>
                {app}
                <Toaster />
            </>
        )
    },
    // ...
})
```

Your application is now ready to [flash toasts from Laravel](/toasts/flashing-from-laravel).

## Server-Side Rendering

The components support [server-side rendering](https://inertiajs.com/docs/v3/advanced/server-side-rendering), such as the `build:ssr` script of the Laravel starter kits. Your SSR entry point needs no changes, since `initNotifications` and `toast` do nothing on the server.

Each component renders the following on the server, and the rest waits for the browser:

- The `NotificationCenter` renders its bell and its closed panel. The badge shows once the browser reads the counts from the shared prop.
- The `NotificationList` renders the page's notifications. Their relative times, such as "5 minutes ago", may differ in the browser, and neither Vue nor React warns about that mismatch.
- The `Toaster` renders nothing. Toasts show once the page hydrates, including the ones Laravel flashed for the page.
- The `NotificationPreferences` component loads the user's preferences in the browser.
