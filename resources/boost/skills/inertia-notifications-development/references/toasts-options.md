<!-- Generated from docs/toasts/options.md with `pnpm docs:guide`. Edit the docs instead. -->

# Toast Options

You may chain the following methods on a toast before you call `flash`. In the browser, the [`toast` function](toasts-browser-toasts.md) takes them as options.

## Description

To add text below the title, pass it to the `description` method:

**Laravel PHP**

```php
Toast::error('Payment failed')
    ->description('Your card was declined.')
    ->flash();
```

**Laravel Rust**

```rust
use inertiaui_notifications::Toast;

Toast::error("Payment failed")
    .description("Your card was declined.")
    .flash()?;
```

```go
// Laravel Go
package payments

import (
	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/web"
)

func Store(r *web.Request) *web.Response {
	// Charge the card...

	notifications.Error("Payment failed").
		Description("Your card was declined.").
		Flash(r)

	return web.Back()
}
```

## Duration

By default, a toast stays open for five to twelve seconds, depending on the length of its text, and a warning for at least eight. Errors, loading toasts, and toasts with [actions](toasts-actions.md) stay open until the user dismisses them or a newer toast replaces them. A toast whose actions all have alternative text closes after its duration.

You may pass a duration in milliseconds to the `duration` method. On Laravel Go, the `Duration` method takes a `time.Duration`. To keep any toast open until the user dismisses it, call `persistent`:

**Laravel PHP**

```php
Toast::info('Backup complete')
    ->duration(10_000)
    ->flash();

Toast::warning('Verify your email address')
    ->persistent()
    ->flash();
```

**Laravel Rust**

```rust
Toast::info("Backup complete")
    .duration(10_000)
    .flash()?;

Toast::warning("Verify your email address")
    .persistent()
    .flash()?;
```

```go
// Laravel Go
notifications.Info("Backup complete").
	Duration(10 * time.Second).
	Flash(r)

notifications.Warning("Verify your email address").
	Persistent().
	Flash(r)
```

To change the defaults for every toast, see [Configuring Toasts](toasts-configuration.md).

## Replacing a Toast by Its ID

You may give a toast an ID with the `id` method, so it replaces the open toast with the same ID instead of adding another one. This is useful for work that spans requests, such as an import:

**Laravel PHP**

```php
// When the import starts
Toast::loading('Importing contacts…')
    ->id("import-{$import->id}")
    ->flash();

// When the next request finds it finished
Toast::success('Contacts imported')
    ->id("import-{$import->id}")
    ->flash();
```

**Laravel Rust**

```rust
// When the import starts
Toast::loading("Importing contacts…")
    .id(format!("import-{}", import.id))
    .flash()?;

// When the next request finds it finished
Toast::success("Contacts imported")
    .id(format!("import-{}", import.id))
    .flash()?;
```

```go
// Laravel Go
// When the import starts
notifications.Loading("Importing contacts…").
	ID(fmt.Sprintf("import-%d", imp.ID)).
	Flash(r)

// When the next request finds it finished
notifications.Success("Contacts imported").
	ID(fmt.Sprintf("import-%d", imp.ID)).
	Flash(r)
```

The replacement restarts the timer. Screen readers announce it again when its type, title, or description differs from the toast it replaces. A toast whose ID matches no open toast is added as usual.

## Progress

To show how much of the work is done, pass a number from 0 to 1 to the `progress` method. The toast shows a bar, which screen readers read as a percentage. With an ID, each request may move the bar of the same toast:

**Laravel PHP**

```php
Toast::loading('Importing contacts…')
    ->id("import-{$import->id}")
    ->description("{$import->processed} of {$import->total} contacts")
    ->progress($import->processed / $import->total)
    ->flash();
```

**Laravel Rust**

```rust
Toast::loading("Importing contacts…")
    .id(format!("import-{}", import.id))
    .description(format!("{} of {} contacts", import.processed, import.total))
    .progress(import.processed as f64 / import.total.max(1) as f64)
    .flash()?;
```

```go
// Laravel Go
notifications.Loading("Importing contacts…").
	ID(fmt.Sprintf("import-%d", imp.ID)).
	Description(fmt.Sprintf("%d of %d contacts", imp.Processed, imp.Total)).
	Progress(float64(imp.Processed) / float64(max(imp.Total, 1))).
	Flash(r)
```

## Images

To show an image in place of the icon, such as the avatar of the person a toast is about, pass its URL to the `image` method. Screen readers still announce the toast's type before its title:

**Laravel PHP**

```php
Toast::info("{$comment->author->name} commented")
    ->description($comment->excerpt)
    ->image($comment->author->avatar_url)
    ->flash();
```

**Laravel Rust**

```rust
Toast::info(format!("{} commented", comment.author.name))
    .description(comment.excerpt)
    .image(comment.author.avatar_url)
    .flash()?;
```

```go
// Laravel Go
notifications.Info(comment.AuthorName + " commented").
	Description(comment.Excerpt).
	Image(comment.AuthorAvatar).
	Flash(r)
```

For toasts from Laravel, the frontend only shows images from relative, `http`, and `https` URLs. In the browser, pass the URL as the `image` option.

## Data

Attach data to a toast when a custom component needs more than the standard fields. The [component that renders the toast's type](toasts-custom-toasts.md#components-per-type) receives it as `toast.data`:

**Laravel PHP**

```php
Toast::make('Sophie invited you to Acme', 'invite')
    ->with(['inviter' => 'Sophie', 'team' => 'Acme', 'role' => 'Editor'])
    ->flash();
```

**Laravel Rust**

```rust
use serde_json::json;

Toast::make("Sophie invited you to Acme", "invite".parse()?)
    .with_data([
        ("inviter".into(), json!("Sophie")),
        ("team".into(), json!("Acme")),
        ("role".into(), json!("Editor")),
    ])
    .flash()?;
```

```go
// Laravel Go
notifications.NewToast("Sophie invited you to Acme").
	Type("invite").
	With(map[string]any{"inviter": "Sophie", "team": "Acme", "role": "Editor"}).
	Flash(r)
```

The toast travels through the session as JSON. Each call to `with`, `with_data`, or `With` adds fields to the data already attached.

## Other Options

You may customize a toast further with the following methods:

**Laravel PHP**

```php
Toast::info('Copied')
    ->icon('clipboard')        // a name from the Toaster's icons prop or an icon resolver, or false for no icon
    ->dismissible(false)       // no dismiss button, Escape, or swipe
    ->position('top-center')   // overrides the Toaster's position
    ->toaster('sidebar')       // shows the toast in the Toaster named "sidebar"
    ->flash();
```

**Laravel Rust**

```rust
use inertiaui_notifications::ToastPosition;

Toast::info("Copied")
    .icon("clipboard")
    .dismissible(false)
    .position(ToastPosition::TopCenter)
    .toaster("sidebar")
    .flash()?;
```

```go
// Laravel Go
notifications.Info("Copied").
	Icon("clipboard").
	Dismissible(false).
	Position(notifications.TopCenter).
	Toaster("sidebar").
	Flash(r)
```

## Defaults for Every Toast

Set defaults once to give new toasts a consistent appearance. The callback below places them in the top-right corner.

**Laravel PHP**

```php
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

**Laravel Rust**

```rust
use inertiaui_notifications::{ToastConfig, ToastPosition};

let builder = builder.with_config(|config, _| {
    config.set(ToastConfig::default()
        .configure_using(|toast| toast.position(ToastPosition::TopRight)));
});
```

```go
// Laravel Go
cfg.ToastDefaults = func(toast *notifications.Toast) {
	toast.Position(notifications.TopRight)
}
```

> [!WARNING] Laravel Octane
> Octane keeps your application in memory between requests. A callback that you register while handling a request, such as in middleware or a controller, therefore stays for every later request, and each request adds another one. Call `Toast::configureUsing` in a service provider only.

Every new toast picks up these defaults, including `Toast::success(...)`. To customize one request in Laravel Rust, install a `ToastConfig` request extension before the toast middleware. On Laravel Go, `cfg.ToastDefaults` applies to every request, and a toast's own options apply after it. In Laravel PHP, the container also accepts a `Toast` subclass.
