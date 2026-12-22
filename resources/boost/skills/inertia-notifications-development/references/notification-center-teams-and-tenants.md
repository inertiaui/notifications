<!-- Generated from docs/notification-center/teams-and-tenants.md with `pnpm docs:guide`. Edit the docs instead. -->

# Teams and Tenants

To keep team activity in its own inbox, attach the team to the message. Use a model with `for` in PHP or an application-defined key with `context` in Rust. On Laravel Go, set the message's `Context` to such a key. Use the same team identity when reading the inbox.

**Laravel PHP**

```php
// In the toInbox() method of an InvoicePaid notification
return InboxMessage::make('Invoice :number paid', ['number' => $this->invoice->number])
    ->for($this->invoice->team);
```

**Laravel Rust**

```rust
let message = InboxMessage::new("Invoice :number paid")
    .title_param("number", invoice.number.clone())
    .context(format!("team:{}", invoice.team_id));
```

```go
// Laravel Go
package notifications

import (
	"context"
	"fmt"

	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/notification"

	"app/models"
)

type InvoicePaid struct {
	Invoice models.Invoice
}

func (n InvoicePaid) Messages(ctx context.Context, user *models.User) (notification.Messages, error) {
	return notification.Messages{
		Channels: []any{notifications.Message{
			Title:   "Invoice :number paid",
			Replace: map[string]any{"number": n.Invoice.Number},
			Context: fmt.Sprintf("team:%d", n.Invoice.TeamID),
		}},
	}, nil
}
```

Resolve the current team from trusted application state. In PHP the resolver belongs in `AppServiceProvider::boot`, and in Rust the authenticated recipient supplies the context. On Laravel Go, the user model's `InboxRoute` method returns it.

**Laravel PHP**

```php
use Illuminate\Http\Request;
use InertiaUI\Notifications\Inbox;

// In the boot() method of your AppServiceProvider
Inbox::resolveContextUsing(fn (Request $request) => $request->user()?->currentTeam);
```

**Laravel Rust**

```rust
// In Receives<Inbox>::route, after your app has checked team membership.
let mut route = InboxRoute::for_model(self);
if let Some(id) = self.current_team_id {
    route = route.context(format!("team:{id}"));
}
Some(route)
```

```go
// Laravel Go
// On the User model, after your app has checked team membership.
func (u User) InboxRoute() notifications.Route {
	if u.CurrentTeamID == nil {
		return notifications.Route{}
	}

	return notifications.Route{Context: fmt.Sprintf("team:%d", *u.CurrentTeamID)}
}
```

A context can identify a team, organization or tenant. Counts, lists and bulk actions include the selected context and notifications without a context, such as a password change.

Outside a team context, all personal notifications and any announcements without a context are visible. The browser forgets its notifications once the user switches context, and ignores real-time notifications and [changes](notification-center-real-time-updates.md#changes-in-other-sessions) of other contexts. You may give an [announcement](notification-center-announcements.md#teams-and-tenants) a context too.

> [!WARNING] UUID and ULID keys
> Laravel Rust and Laravel Go accept string context keys. PHP context models with UUID or ULID keys need a change to the published notifications and announcements migrations before you run them. Change `nullableMorphs('context', ...)` to `nullableUuidMorphs('context', ...)` or `nullableUlidMorphs('context', ...)`, and keep the name of the index.

## Counting in Another Context

To count another team’s inbox, for instance in a background job, pass the recipient and that team’s context explicitly.

**Laravel PHP**

```php
use InertiaUI\Notifications\Inbox;

Inbox::countsInContext($user, $user->currentTeam)->unread; // 3
```

**Laravel Rust**

```rust
let mut scope = center.scope(&recipient).await?;
scope.context = Some(format!("team:{}", team.id));
let unread = center.inbox.counts(&scope).await?.unread;
```

```go
// Laravel Go
counts, err := notifications.CountsIn(ctx, &user, fmt.Sprintf("team:%d", team.ID))
if err != nil {
	return err
}

unread := counts.Unread // 3
```

For a count across all teams, pass `null` in PHP or set `scope.context` to `None` in Rust. On Laravel Go, pass an empty context. This includes all personal notifications and announcements without a context.

## Starter Kit Teams

If the current team lives in the URL, such as `/{current_team}/dashboard`, use the team in that URL when serving the inbox. The PHP starter kits use `EnsureTeamMembership` to validate it and set the user’s `currentTeam`.

When a user has two teams open in separate tabs, each tab’s inbox requests should retain their own team. Mount the inbox under a team-specific path and authenticate membership on every request.

**Laravel PHP**

```php
use App\Http\Middleware\EnsureTeamMembership;

Route::prefix('{current_team}')
    ->middleware(['auth', EnsureTeamMembership::class])
    ->group(function () {
        Route::inertiaNotifications();
    });
```

**Laravel Rust**

```rust
// Mount the inbox under a team-specific path.
let routes = inertiaui_notifications::router_at(center.clone(), "/teams/{team}/inbox");

// In the Inertia handler, after checking membership of the team in this URL:
recipient.context = Some(format!("team:{}", team.id));
let path = format!("/teams/{}/inbox", team.id);
let shared = center.shared_prop_at(&recipient, device_cookie, &path).await?;
```

PHP’s starter kits register URL defaults for the current team. The Laravel Rust provider uses a static prefix. To use a route parameter instead, mount `router_at` with membership middleware that supplies the authorized `Recipient` for that team. Laravel Go mounts the routes at the static `cfg.Prefix` and has no team-specific path yet.

The [web push](notification-center-web-push.md) service worker uses an application-wide path outside the team routes, `/_inertia-notifications/push/worker.js` by default. Each device shares one worker and subscription across teams.

The [push-open route](notification-center-web-push.md#how-it-works) also stays outside the team routes, at `/_inertia-notifications/{id}/open` by default. Jobs can build the link without a current team, and the authenticated recipient can open a personal notification from any team.

## Prefixed Broadcast Channels

Some multi-tenancy packages, such as [Tenancy for Laravel](https://v4.tenancyforlaravel.com/broadcasting/), prefix each tenant's broadcast channels. The channel in the [shared prop](notification-center-configuration.md#the-shared-prop) has no prefix, so give the `echo` option a `private` method that adds it:

```js
initNotifications({
    inbox: {
        echo: () => ({
            private: (channel) => window.Echo.private(`${window.tenantKey}.${channel}`),
            socketId: () => window.Echo.socketId(),
            connector: window.Echo.connector,
        }),
    },
})
```

## Tenant Databases

Multi-tenancy packages such as [Tenancy for Laravel](https://tenancyforlaravel.com) may give each tenant a database of its own, and switch the default database connection to it. To keep the package's tables in the central database with your users, set the `connection` option to the name of the central connection. In PHP, the option sits at the top of the published configuration. In Rust, it's a field of `CenterConfig`, and on Laravel Go it's `cfg.Connection`:

**Laravel PHP**

```php
// config/inertia-notifications.php

return [
    'connection' => 'central',
    // ...
];
```

**Laravel Rust**

```rust
use inertiaui_notifications::CenterConfig;

// Inside Application::configure().with_config(|config, _| { ... })
let center = config.section_mut::<CenterConfig>();
center.connection = Some("central".into());
```

```go
// Laravel Go
cfg.Connection = "central"
```

PHP and Laravel Go read the `INERTIA_NOTIFICATIONS_DB_CONNECTION` environment variable by default, so you may set that variable in your `.env` file instead. Without the option, the tables use the default connection. Laravel Go refuses to boot once the option names a connection that `config.Database.Connections` lacks.

The package reads and writes every table on this connection, in the requests of a tenant and in commands that run outside one, such as `inertia-notifications:send-digests`. Its migrations create the tables on this connection as well.
