# Inertia Notifications for Laravel Go

> [!WARNING]
> Inertia Notifications for Laravel Go is in beta, like Laravel Go itself. Releases before 1.0 may include breaking changes.

Toasts, a notification center and notification preferences for Laravel Go apps, with the same Vue and React components as [Inertia Notifications for Laravel PHP](https://github.com/inertiaui/notifications). Flash a toast from a handler, or send a notification to the notification center next to its email.

**Read the [documentation](https://inertiaui.com/inertia-notifications/docs/installation) to install the module and the frontend package.**

The module is in beta, so the command names its version:

```sh
go get github.com/inertiaui/notifications/go@v0.1.0-beta.4
```

It requires Go 1.27 or later and works with Laravel Go 0.5, 0.6 and 0.7. Add `notifications.New[models.User]()` to the `Packages` of your application's options, and add the notification center's prop to the `share` function of your Inertia middleware:

```go
package bootstrap

import (
	notifications "github.com/inertiaui/notifications/go"
	laravel "go.laravel.com"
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
		notifications.Prop: notifications.Shared(r),
	}, nil
}
```

Then flash a toast from a handler, and the next page shows it:

```go
func Update(r *web.Request) *web.Response {
	// Save the profile...

	notifications.Success("Profile saved").Flash(r)

	return web.Back()
}
```

To send a notification to the notification center, return a `notifications.Message` in the `Channels` of a notification's messages:

```go
func (n InvoicePaid) Messages(user *models.User) (notification.Messages, error) {
	return notification.Messages{
		Channels: []any{notifications.Message{
			Title:    "Invoice :number paid",
			Replace:  map[string]any{"number": n.Invoice.Number},
			URL:      "/invoices/" + strconv.FormatInt(n.Invoice.ID, 10),
			Category: "billing",
		}},
	}, nil
}
```

## Testing

The module's tests run from this directory, on an in-memory SQLite database, or on the database in `TEST_DATABASE_URL`. The module in `examples/docs` compiles the examples in the docs, and the example app in `examples/laravel` runs the browser tests:

```sh
go test -race ./...
TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1/notifications go test ./...
```

## License

The MIT License (MIT). Please see the [license file](LICENSE.md) for more information.
