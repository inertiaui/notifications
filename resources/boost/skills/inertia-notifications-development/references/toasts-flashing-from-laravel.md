<!-- Generated from docs/toasts/flashing-from-laravel.md with `pnpm docs:guide`. Edit the docs instead. -->

# Flashing Toasts From Laravel

Call `flash` when a request completes an action the user should know about. After a successful profile save, for example, the confirmation appears on the page the redirect opens.

**Laravel PHP**

```php
use InertiaUI\Notifications\Toast;

Toast::success('Profile saved')->flash();

return back();
```

**Laravel Rust**

```rust
use inertiaui_notifications::Toast;
use laravel::http::Redirect;

async fn save_profile() -> laravel::Result<Redirect> {
    Toast::success("Profile saved").flash()?;
    Ok(Redirect::back())
}
```

```go
// Laravel Go
package profile

import (
	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/web"
)

func Update(r *web.Request) *web.Response {
	notifications.Success("Profile saved").Flash(r)

	return web.Back()
}
```

Choose the constructor for the type of feedback you want to show.

**Laravel PHP**

```php
Toast::make('Export queued');           // default
Toast::info('New version available');
Toast::success('Profile saved');
Toast::warning('Storage almost full');
Toast::error('Payment failed');
Toast::loading('Importing contacts…');  // shows a spinner and stays open
```

**Laravel Rust**

```rust
Toast::new("Export queued");
Toast::info("New version available");
Toast::success("Profile saved");
Toast::warning("Storage almost full");
Toast::error("Payment failed");
Toast::loading("Importing contacts…");
```

```go
// Laravel Go
notifications.NewToast("Export queued")
notifications.Info("New version available")
notifications.Success("Profile saved")
notifications.Warning("Storage almost full")
notifications.Error("Payment failed")
notifications.Loading("Importing contacts…")
```

To add types of your own, such as `deployment`, see [Custom Types](toasts-custom-toasts.md#custom-types).

You may flash more than one toast in a request. They appear in the order you flashed them.

To add a description, a duration, an image, and other options to a toast, see [Toast Options](toasts-options.md). To add buttons, see [Toast Actions](toasts-actions.md).

## Redirects and Inertia Responses

Flash the message before returning an Inertia page or a redirect. In PHP you can also attach it to the response directly.

**Laravel PHP**

```php
return back()->toast(Toast::success('Profile saved'));

return redirect()
    ->route('invoices.index')
    ->toast('Invoice deleted');

return Inertia::render('Dashboard')->toast(Toast::info('Welcome back'));
```

**Laravel Rust**

```rust
use inertiaui_notifications::Toast;
use laravel::{http::Redirect, inertia};

async fn save() -> laravel::Result<Redirect> {
    Toast::success("Profile saved").flash()?;
    Ok(Redirect::back())
}

async fn destroy() -> laravel::Result<Redirect> {
    Toast::new("Invoice deleted").flash()?;
    Ok(Redirect::to("/invoices"))
}

async fn dashboard() -> laravel::Result<inertia::Page> {
    Toast::info("Welcome back").flash()?;
    Ok(inertia::render("Dashboard", inertia::Props::new()))
}
```

```go
// Laravel Go
func Save(r *web.Request) *web.Response {
	notifications.Success("Profile saved").Flash(r)

	return web.Back()
}

func Destroy(r *web.Request) *web.Response {
	notifications.NewToast("Invoice deleted").Flash(r)

	return web.Redirect("/invoices")
}

func Dashboard(r *web.Request) *web.Response {
	notifications.Info("Welcome back").Flash(r)

	return inertia.Render("Dashboard")
}
```

The PHP response helper also accepts a title and an optional type, such as `->toast('Invoice deleted', 'success')`.

## Translation

Use translation keys and replacements in titles, descriptions, and the labels, alternative text, and results of actions.

**Laravel PHP**

```php
Toast::success('invoices.sent', ['number' => $invoice->number])
    ->description('invoices.sent_to', ['email' => $invoice->email])
    ->flash();
```

**Laravel Rust**

```rust
use inertiaui_notifications::{Toast, translated};

Toast::success(translated("invoices.sent", [("number", invoice.number.as_str())]))
    .description(translated("invoices.sent_to", [("email", invoice.email.as_str())]))
    .flash()?;
```

```go
// Laravel Go
notifications.Success("invoices.sent", map[string]any{"number": invoice.Number}).
	Description("invoices.sent_to", map[string]any{"email": invoice.Email}).
	Flash(r)
```

PHP uses Laravel’s translator. Set `translate` to `false` in `config/inertia-notifications.php` to use literal text. Rust interpolates replacements into the key by default. Set `ToastConfig::translator` in your application configuration to use a catalog. Its callback takes the key and replacements and returns the translated text. For a locale selected per request, install a `ToastConfig` request extension before the toast middleware.

Laravel Go keeps the text as it is and replaces its `:name` placeholders by default. To use a catalog, set `cfg.Translate` in the package's configuration. It takes a context and the key and returns the translated text, and the package then replaces the placeholders in that text. The `Flash` method passes the request as the context, so the function may read a locale selected per request.

## How Flashing Works

The `flash` method adds the toast to the `inertiaui.toasts` key of [Inertia's flash data](https://inertiajs.com/docs/v3/data-props/flash-data). Inertia does not save flash data in the browser history, and each flashed toast has a unique `uuid`. A flashed toast therefore shows only once.

Laravel keeps flash data for one request, and Inertia keeps it through redirects, location responses, and the reload after you deploy new assets. A flashed toast therefore shows on the next page, unless another request that renders no page, such as a `fetch` call, reaches your application first. Code that runs without a session, such as a queued job, has no next page, so the `flash` method does nothing there. To show the toasts that you flash during a `useHttp` request as soon as its response arrives, see [Toasts From JSON Endpoints](toasts-json-endpoints.md).

To use a different key, configure it on the server and in the frontend.

**Laravel PHP**

```bash
php artisan vendor:publish --tag=inertia-notifications-config
# In config/inertia-notifications.php, set flash_key to notifications.
```

**Laravel Rust**

```rust
use inertiaui_notifications::ToastConfig;

let builder = builder.with_config(|config, _| {
    config.set(ToastConfig::default().flash_key("notifications"));
});
```

```go
// Laravel Go
cfg.FlashKey = "notifications"
```

Then pass the same key to `initNotifications` in your frontend entry point:

```js
initNotifications({ flashKey: 'notifications' })
```

## Typing the Flash Data

The package exports the `InertiaUIFlashData` type, which describes the package's key in Inertia's flash data. To type `page.flash` in TypeScript, add the type to the `flashDataType` of your Inertia configuration, together with your own flash data:

```ts
import type { InertiaUIFlashData } from '@inertiaui/notifications-vue'

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        flashDataType: InertiaUIFlashData & {
            message?: string
        }
    }
}
```

With a custom `flash_key`, pass the key as the type argument, such as `InertiaUIFlashData<'notifications'>`. Each toast under `toasts` has the `FlashedToast` type. The package does not declare `flashDataType` itself, because TypeScript rejects two different declarations of it.

## Starter Kit Toasts

If your starter kit uses Sonner, its listener may already read a `toast` object from Inertia flash data. Laravel’s PHP React and Vue starter kits use this shape.

**Laravel PHP**

```php
Inertia::flash('toast', ['type' => 'success', 'message' => __('Profile updated.')]);
```

**Laravel Rust**

```rust
laravel::inertia::flash(
    "toast",
    serde_json::json!({"type": "success", "message": "Profile updated."}),
)?;
```

```go
// Laravel Go
inertia.Flash(r, "toast", map[string]any{"type": "success", "message": "Profile updated."})
```

To show these toasts, replace Sonner’s `Toaster` with the package’s [Toaster](installation.md#render-the-toaster). Then either flash from your handlers or keep the existing `toast` key and forward it in your frontend listener. The PHP [install command](installation.md#run-the-install-command) lists the steps when it detects a supported starter kit.

The Vue starter kit renders sonner's `Toaster` in the `resources/js/layouts/app/AppSidebarLayout.vue` and `resources/js/layouts/app/AppHeaderLayout.vue` layouts. The React starter kit renders it in the `withApp` option of `createInertiaApp`, in `resources/js/app.tsx`. Import the package's `Toaster` there instead of the kit's:

```js
// Vue
import { Toaster } from '@inertiaui/notifications-vue'
```

```js
// React
import { Toaster } from '@inertiaui/notifications-react'
```

### Moving to the Toast Class

Use the constructor for the message type and pass translation keys and replacements to the toast. It will go through the same flash handling as other server toasts.

**Laravel PHP**

```php
use InertiaUI\Notifications\Toast;

Toast::success('Profile updated.')->flash();

Toast::success('You left the team ":name"', ['name' => $team->name])->flash();
```

**Laravel Rust**

```rust
use inertiaui_notifications::{Toast, translated};

Toast::success("Profile updated.").flash()?;
let text = translated("You left the team \":name\"", [("name", team.name.as_str())]);
Toast::success(text).flash()?;
```

```go
// Laravel Go
notifications.Success("Profile updated.").Flash(r)

notifications.Success(`You left the team ":name"`, map[string]any{"name": team.Name}).Flash(r)
```

The starter kits with teams flash more toasts, in their team, invitation, and member controllers. Once moved, these toasts work like every other flashed toast. They may show from the response header of a [JSON endpoint](toasts-json-endpoints.md), and the [testing helpers](toasts-testing.md) see them.

Once every call is moved, you may delete the kit's toast listener. In the Vue starter kit, delete `resources/js/lib/flashToast.ts` and its call in `resources/js/app.ts`. In the React starter kit, delete `resources/js/components/ui/sonner.tsx` and the `resources/js/hooks/use-flash-toast.ts` hook that it calls.

### Keeping the Starter Kit Calls

To show the toasts without changing your controllers, pass the kit's toasts to the package's `toast` function instead of sonner's.

In the Vue starter kit, the listener in `resources/js/lib/flashToast.ts` already passes each toast to `toast[data.type]`. Import `toast` from the package instead of `vue-sonner`:

```ts
import { toast } from '@inertiaui/notifications-vue'
```

In the React starter kit, the listener is the `resources/js/hooks/use-flash-toast.ts` hook, which sonner's component in `resources/js/components/ui/sonner.tsx` calls. Delete both files, and listen for Inertia's `flash` event in `resources/js/app.tsx` instead, next to `initNotifications`:

```tsx
import { router } from '@inertiajs/react'
import { toast } from '@inertiaui/notifications-react'

router.on('flash', (event) => {
    const data = event.detail.flash.toast

    if (data) {
        toast[data.type](data.message)
    }
})
```

TypeScript needs the type of the kit's toast to check this listener. Add it to the `flashDataType` in `resources/js/types/global.d.ts`, together with the package's flash data, as [Typing the Flash Data](#typing-the-flash-data) describes. The kit defines the `FlashToast` type in `resources/js/types/ui.ts`:

```ts
import type { InertiaUIFlashData } from '@inertiaui/notifications-react'
import type { FlashToast } from '@/types/ui'

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        flashDataType: InertiaUIFlashData & {
            toast?: FlashToast
        }
        sharedPageProps: {
            // ...
        }
    }
}
```

> [!WARNING] Browser toasts
> These toasts are [browser toasts](toasts-browser-toasts.md), so the testing helpers do not see them, and they never show from the response header of a [JSON endpoint](toasts-json-endpoints.md). Move them to the `Toast` class to get both.
