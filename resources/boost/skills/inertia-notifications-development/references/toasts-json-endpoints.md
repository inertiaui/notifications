<!-- Generated from docs/toasts/json-endpoints.md with `pnpm docs:guide`. Edit the docs instead. -->

# Toasts From JSON Endpoints

To show a toast as soon as a `useHttp` request returns, register toast handling in the session-backed web middleware group. It reads the final response after Inertia and attaches the toasts to the JSON response headers.

**Laravel PHP**

```php
use App\Http\Middleware\HandleInertiaRequests;
use Illuminate\Foundation\Application;
use Illuminate\Foundation\Configuration\Middleware;
use InertiaUI\Notifications\Http\Middleware\AddFlashedToastsToResponseHeaders;

return Application::configure(basePath: dirname(__DIR__))
    ->withMiddleware(function (Middleware $middleware): void {
        $middleware->web(append: [
            AddFlashedToastsToResponseHeaders::class,
            HandleInertiaRequests::class,
        ]);
    })
    ->create();
```

**Laravel Rust**

```rust
use inertiaui_notifications as notifications;

// In the application's with_middleware callback
middleware.web(|web| {
    web.append(notifications::middleware::<User>(HandleInertiaRequests));
});
```

On Laravel Go, the package adds its toast middleware to the `web` group itself.

Flash a toast in the handler as usual. The middleware sends it in the `X-InertiaUI-Toasts` response header, which the frontend reads.

**Laravel PHP**

```php
use App\Models\Message;
use InertiaUI\Notifications\Toast;

class MessageController extends Controller
{
    public function archive(Message $message)
    {
        $message->archive();

        Toast::make('Message archived')->flash();

        return response()->json(['archived' => true]);
    }
}
```

**Laravel Rust**

```rust
use inertiaui_notifications::Toast;
use laravel::http::Json;
use serde_json::{Value, json};

async fn archive() -> laravel::Result<Json<Value>> {
    // Archive the message here.
    Toast::new("Message archived").flash()?;
    Ok(Json(json!({"archived": true})))
}
```

```go
// Laravel Go
package messages

import (
	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/web"
)

func Archive(r *web.Request) *web.Response {
	// Archive the message...

	notifications.NewToast("Message archived").Flash(r)

	return web.JSON(map[string]bool{"archived": true})
}
```

The middleware only handles the requests of Inertia's HTTP client, which sends the same header to say that it reads toasts from responses. A response that renders a page, redirects, or sends the browser to another URL leaves the toasts flashed for the next page. Toasts that an earlier request flashed for the next page go in the header too, so they show right away.

You can attach toasts directly to a JSON or empty response, including on stateless routes called with `fetch`.

**Laravel PHP**

```php
return response()
    ->json(['copied' => true])
    ->withToasts(Toast::success('Copied'), 'Shared with your team');

return response()
    ->noContent()
    ->withToasts(Toast::success('Deleted'));
```

**Laravel Rust**

```rust
use axum::{Json, http::StatusCode};
use inertiaui_notifications::toast::{Toast, ToastResponseExt};
use serde_json::json;

let copied = Json(json!({"copied": true})).with_toasts([
    Toast::success("Copied"), Toast::new("Shared with your team"),
])?;

let deleted = StatusCode::NO_CONTENT.with_toasts([Toast::success("Deleted")])?;

// Return the chosen Axum response from a Laravel handler.
let response = laravel::http::Response::new(copied);
```

```go
// Laravel Go
func Copy(r *web.Request) *web.Response {
	return notifications.WithToasts(r, web.JSON(map[string]bool{"copied": true}),
		notifications.Success("Copied"),
		notifications.NewToast("Shared with your team"),
	)
}

func Destroy(r *web.Request) *web.Response {
	return notifications.WithToasts(r, web.NoContent(), notifications.Success("Deleted"))
}
```

The frontend reads the header from every response that goes through Inertia's HTTP client. For a `fetch` response, pass its headers to `toast.fromHeaders`:

```js
const response = await fetch('/api/copy', { method: 'POST' })

toast.fromHeaders(response.headers)
```
