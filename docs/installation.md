---
title: Installation
description: Install the Laravel PHP package, the Laravel Rust provider or the Laravel Go package, then configure the shared Vue or React package, Tailwind CSS and the Toaster.
---

# Installation

## Install the Backend {#install-the-composer-package}

Install Inertia Notifications with your application's package manager. The Laravel Rust crate and the Laravel Go module are in beta, so their commands name the version.

::: code-group

```bash [Laravel PHP]
composer require inertiaui/notifications
```

```bash [Laravel Rust]
cargo add inertiaui-notifications@0.2.0-beta.3
```

```bash [Laravel Go]
go get github.com/inertiaui/notifications/go@v0.1.0-beta.3
```

:::

Inertia Notifications for Laravel Rust uses the published `laravel-rust` crate. Keep the framework dependency supplied by the [official application starter](https://github.com/laravel/rust). The crate requires `laravel-rust` 0.5. Applications on 0.4 must update their framework dependency to 0.5. Inertia Notifications for Laravel Go requires Go 1.27 or later and Laravel Go 0.5. Applications on Laravel Go 0.3 or 0.4 must update `go.laravel.com` to 0.5.

## Configure the Backend {#run-the-install-command}

The PHP installer publishes configuration and migrations. In Laravel Rust, register the provider, which adds the package's migrations to your application's, and wrap the app's Inertia middleware in the web group. In Laravel Go, add the package to the `Packages` of your application's options, and share its prop from the `share` function of your Inertia middleware, both in `bootstrap/app.go`.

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
        providers.add(Notifications::<User>::default());
    })
    .with_middleware(|middleware, _| {
        middleware.web(|web| {
            web.append(notifications::middleware::<User>(HandleInertiaRequests));
        });
    })
```

```go [Laravel Go]
package bootstrap

import (
	notifications "github.com/inertiaui/notifications/go"
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/inertia"
	"go.laravel.com/web"

	"app/models"
)

func Options() laravel.Options {
	return laravel.Options{
		Packages: []laravel.Package{notifications.New[models.User]()},

		// ...
	}
}

func share(r *web.Request) (inertia.Props, error) {
	return inertia.Props{
		"name":             config.From(r).App.Name,
		notifications.Prop: notifications.Shared(r),
	}, nil
}
```

:::

The PHP command skips files you already published and prints the frontend setup steps. For a PHP starter kit, it also explains how to [move existing toasts](/toasts/flashing-from-laravel#starter-kit-toasts).

Use your existing session guard when your application already has one. The example uses Laravel’s Eloquent `Users<User>` provider. Implement `Receives<Inbox>` as shown in [notification center setup](/notification-center/setup). The notifications middleware wraps `HandleInertiaRequests` once to share the inbox count and deliver toasts. The notification tables live on the application's default database connection, which may use SQLite, PostgreSQL, MySQL or MariaDB. To configure the center in code, such as for [Web Push](/notification-center/web-push), pass a prepared center to `Notifications::<User>::new(center)`.

In Laravel Go, `notifications.New` takes your user model as its type parameter, and the functions you pass to it change the [configuration](/notification-center/configuration). The package registers its routes, migrations, broadcast channels and console commands, and adds the toast middleware to the `web` group. Go lists the module as `// indirect` in your `go.mod` file until your code imports it, so run `go mod tidy` once you've added the package. Then run `laravel migrate` to create the notification tables on your default database connection, which may use SQLite, PostgreSQL, MySQL or MariaDB.

The module's package is named `notifications`, and Laravel Go suggests an `app/notifications` package for your application's own notifications. A file that imports both gives one of them another name, such as `appnotifications "app/notifications"`, as the examples in these docs do.

### Laravel Boost (Laravel PHP)

Laravel Boost discovers guidelines and skills from the packages in `boost.json`. The interactive installer offers to add `inertiaui/notifications` and update Boost. For a non-interactive installation, add `"inertiaui/notifications"` to the `packages` array in `boost.json` and run the update command.

```bash
php artisan boost:update
```

## Install the Frontend Package

Vue and React use the same packages with Laravel PHP, Laravel Rust and Laravel Go.

### Installing From npm

Install the client for your frontend framework. With Laravel PHP, match its version to the Composer package or local checkout. The Laravel Rust crate and the Laravel Go module have versions of their own, so install the latest release of the client with them.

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
