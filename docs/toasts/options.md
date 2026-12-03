---
title: Toast Options
description: Give a toast a description, a duration, an ID that replaces an open toast, a progress bar, an image, data, an icon, and a position, and set defaults for subsequent toasts.
---

<script setup>
import DocsExample from '../.vitepress/theme/components/DocsExample.vue'
import LiveToastOptionsDemo from '../.vitepress/theme/components/LiveToastOptionsDemo.vue'
</script>

# Toast Options

You may chain the following methods on a toast before you call `flash`. In the browser, the [`toast` function](/toasts/browser-toasts) takes them as options.

## Description

To add text below the title, pass it to the `description` method:

::: code-group

```php [Laravel PHP]
Toast::error('Payment failed')
    ->description('Your card was declined.')
    ->flash();
```

```rust [Laravel Rust]
use inertia_notifications_laravel::Toast;

Toast::error("Payment failed")
    .description("Your card was declined.")
    .flash()?;
```

:::

## Duration

By default, a toast stays open for five to twelve seconds, depending on the length of its text, and a warning for at least eight. Errors, loading toasts, and toasts with [actions](/toasts/actions) stay open until the user dismisses them or a newer toast replaces them. A toast whose actions all have alternative text closes after its duration.

You may pass a duration in milliseconds to the `duration` method. To keep any toast open until the user dismisses it, call `persistent`:

<DocsExample>
    <LiveToastOptionsDemo example="duration" />
</DocsExample>

::: code-group

```php [Laravel PHP]
Toast::info('Backup complete')
    ->duration(10_000)
    ->flash();

Toast::warning('Verify your email address')
    ->persistent()
    ->flash();
```

```rust [Laravel Rust]
# use inertia_notifications_laravel::Toast;
Toast::info("Backup complete")
    .duration(10_000)
    .flash()?;

Toast::warning("Verify your email address")
    .persistent()
    .flash()?;
```

:::

To change the defaults for every toast, see [Configuring Toasts](/toasts/configuration).

## Replacing a Toast by Its ID

You may give a toast an ID with the `id` method, so it replaces the open toast with the same ID instead of adding another one. This is useful for work that spans requests, such as an import:

::: code-group

```php [Laravel PHP]
// When the import starts
Toast::loading('Importing contacts…')
    ->id("import-{$import->id}")
    ->flash();

// When the next request finds it finished
Toast::success('Contacts imported')
    ->id("import-{$import->id}")
    ->flash();
```

```rust [Laravel Rust]
# use inertia_notifications_laravel::Toast;
# let import = Import::default();
// When the import starts
Toast::loading("Importing contacts…")
    .id(format!("import-{}", import.id))
    .flash()?;

// When the next request finds it finished
Toast::success("Contacts imported")
    .id(format!("import-{}", import.id))
    .flash()?;
```

:::

The replacement restarts the timer. Screen readers announce it again when its type, title, or description differs from the toast it replaces. A toast whose ID matches no open toast is added as usual.

## Progress

To show how much of the work is done, pass a number from 0 to 1 to the `progress` method. The toast shows a bar, which screen readers read as a percentage. With an ID, each request may move the bar of the same toast:

<DocsExample>
    <LiveToastOptionsDemo example="progress" />
</DocsExample>

::: code-group

```php [Laravel PHP]
Toast::loading('Importing contacts…')
    ->id("import-{$import->id}")
    ->description("{$import->processed} of {$import->total} contacts")
    ->progress($import->processed / $import->total)
    ->flash();
```

```rust [Laravel Rust]
# use inertia_notifications_laravel::Toast;
# let import = Import::default();
Toast::loading("Importing contacts…")
    .id(format!("import-{}", import.id))
    .description(format!("{} of {} contacts", import.processed, import.total))
    .progress(import.processed as f64 / import.total.max(1) as f64)
    .flash()?;
```

:::

## Images

To show an image in place of the icon, such as the avatar of the person a toast is about, pass its URL to the `image` method. Screen readers still announce the toast's type before its title:

<DocsExample>
    <LiveToastOptionsDemo example="image" />
</DocsExample>

::: code-group

```php [Laravel PHP]
Toast::info("{$comment->author->name} commented")
    ->description($comment->excerpt)
    ->image($comment->author->avatar_url)
    ->flash();
```

```rust [Laravel Rust]
# use inertia_notifications_laravel::Toast;
# let comment = Comment::default();
Toast::info(format!("{} commented", comment.author.name))
    .description(comment.excerpt)
    .image(comment.author.avatar_url)
    .flash()?;
```

:::

For toasts from Laravel, the frontend only shows images from relative, `http`, and `https` URLs. In the browser, pass the URL as the `image` option.

## Data

Attach data to a toast when a custom component needs more than the standard fields. The [component that renders the toast's type](/toasts/custom-toasts#components-per-type) receives it as `toast.data`:

::: code-group

```php [Laravel PHP]
Toast::make('Sophie invited you to Acme', 'invite')
    ->with(['inviter' => 'Sophie', 'team' => 'Acme', 'role' => 'Editor'])
    ->flash();
```

```rust [Laravel Rust]
# use inertia_notifications_laravel::Toast;
use serde_json::json;

Toast::make("Sophie invited you to Acme", "invite".parse()?)
    .with_data([
        ("inviter".into(), json!("Sophie")),
        ("team".into(), json!("Acme")),
        ("role".into(), json!("Editor")),
    ])
    .flash()?;
```

:::

The toast travels through the session as JSON. Each call to `with` or `with_data` adds fields to the data already attached.

## Other Options

You may customize a toast further with the following methods:

<DocsExample>
    <LiveToastOptionsDemo example="other" />
</DocsExample>

::: code-group

```php [Laravel PHP]
Toast::info('Copied')
    ->icon('clipboard')        // a name from the Toaster's icons prop or an icon resolver, or false for no icon
    ->dismissible(false)       // no dismiss button, Escape, or swipe
    ->position('top-center')   // overrides the Toaster's position
    ->toaster('sidebar')       // shows the toast in the Toaster named "sidebar"
    ->flash();
```

```rust [Laravel Rust]
# use inertia_notifications_laravel::Toast;
use inertia_notifications_laravel::ToastPosition;

Toast::info("Copied")
    .icon("clipboard")
    .dismissible(false)
    .position(ToastPosition::TopCenter)
    .toaster("sidebar")
    .flash()?;
```

:::

## Defaults for Every Toast

Set defaults once to give new toasts a consistent appearance. The callback below places them in the top-right corner.

::: code-group

```php [Laravel PHP]
use Illuminate\Support\ServiceProvider;
use InertiaUI\Notifications\Toast;

class AppServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        Toast::configureUsing(fn (Toast $toast) => $toast->position('top-right'));
    }
}
```

```rust [Laravel Rust]
use inertia_notifications_laravel::{ToastConfig, ToastPosition};

let builder = builder.with_config(|config, _| {
    config.set(ToastConfig::default()
        .configure_using(|toast| toast.position(ToastPosition::TopRight)));
});
```

:::

> [!WARNING] Laravel Octane
> Octane keeps your application in memory between requests. A callback that you register while handling a request, such as in middleware or a controller, therefore stays for every later request, and each request adds another one. Call `Toast::configureUsing` in a service provider only.

Every new toast picks up these defaults, including `Toast::success(...)`. To customize one request in Laravel Rust, install a `ToastConfig` request extension before the toast middleware. In Laravel PHP, the container also accepts a `Toast` subclass.
