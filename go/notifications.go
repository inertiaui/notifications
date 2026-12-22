// Package notifications is Inertia Notifications for Laravel Go: toasts, a notification center
// and notification preferences for Inertia apps, with the same Vue and React components as
// Inertia Notifications for Laravel PHP and Laravel Rust.
//
// Flash a toast from a handler, and the next page shows it:
//
//	func Update(r *web.Request) *web.Response {
//		// Save the profile...
//
//		notifications.Success("Profile saved").Flash(r)
//
//		return web.Back()
//	}
//
// Send a notification to the notification center by returning a [Message] in the Channels of a
// notification's messages, next to its email:
//
//	func (n InvoicePaid) Messages(ctx context.Context, user *models.User) (notification.Messages, error) {
//		return notification.Messages{
//			Channels: []any{notifications.Message{
//				Title:    "Invoice :number paid",
//				Replace:  map[string]any{"number": n.Invoice.Number},
//				URL:      "/invoices/" + strconv.FormatInt(n.Invoice.ID, 10),
//				Category: "billing",
//			}},
//		}, nil
//	}
//
// Install the package with [New] in the Packages of laravel.Options, and share the notification
// center's [Prop] from the application's Inertia share function with [Shared].
package notifications

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/auth"
	"go.laravel.com/config"
	"go.laravel.com/event"
	"go.laravel.com/model"
	"go.laravel.com/notification"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	"github.com/inertiaui/notifications/go/internal/recording"
)

const (
	// Prop is the Inertia prop that holds the notification center's counts and settings.
	Prop = "inertiauiInbox"
	// DefaultPrefix is the default URL path of the notification center's routes.
	DefaultPrefix = "/_inertia-notifications"
	// AnnouncementsChannel is the private broadcast channel of published announcements, used
	// while Config.BroadcastAnnouncements is on.
	AnnouncementsChannel = "inertiaui.announcements"
	// HeaderToasts is the response header that carries toasts for a request that Inertia's HTTP
	// client or fetch sent, such as to a JSON endpoint.
	HeaderToasts = "X-InertiaUI-Toasts"
	// ChannelName is the name of the inbox notification channel.
	ChannelName = "inertia-notifications.inbox"

	// sessionFlashKey is the session key under which go.laravel.com/inertia keeps flash data.
	sessionFlashKey = "inertia.flash_data"
)

// Config holds the package's settings. [DefaultConfig] returns the defaults, and the functions
// passed to [New] change them.
type Config struct {
	// FlashKey is the key of the Inertia flash data that carries the toasts. Pass the same key to
	// initNotifications({ flashKey }) in the frontend when you change it. Defaults to "inertiaui".
	FlashKey string
	// Translate translates a toast or notification text, or its translation key, for the current
	// request, such as with the application's own translation files. Nil returns the text as it is.
	Translate func(ctx context.Context, key string) string
	// ToastDefaults sets the options every toast starts with, such as a position or duration.
	// The toast's own options apply after it.
	ToastDefaults func(t *Toast)

	// Connection is the database connection in config.Database.Connections that holds the
	// package's tables, such as the central database of a multi-tenant application whose requests
	// run on the database of a tenant. The package reads and writes its tables on it, in requests
	// and in its commands, and its migrations create them there. The code the package calls back
	// into, such as the user model, DigestMail and Translate, keeps the connection of the caller's
	// context. A write commits on Connection right away, unless the caller's context holds a
	// transaction on it, and the broadcasts of a change still wait for the caller's transaction.
	// Empty keeps the tables on the connection of each context. Defaults to the
	// INERTIA_NOTIFICATIONS_DB_CONNECTION environment variable.
	Connection string

	// Prefix is the URL path of the notification center's routes. Defaults to DefaultPrefix.
	Prefix string
	// PerPage is the number of notifications on a page of the panel and the inbox page, from 1 to
	// 100. Defaults to 20.
	PerPage int
	// PruneAfter is how old notifications grow before inertia-notifications:prune deletes them. Zero
	// keeps them. Defaults to 90 days.
	PruneAfter time.Duration
	// Actions are what users may do besides reading notifications: "snooze", "archive", "mute" and
	// "delete". Defaults to every action but delete.
	Actions []string
	// Selectable lets users select notifications and change them together. Defaults to true.
	Selectable bool
	// Tabs are custom tabs, shown after the built-in tabs.
	Tabs []Tab
	// CategoryFilter are the category buttons below the tabs, in the order they show.
	CategoryFilter []FilterCategory
	// Throttle limits how many toasts and real-time arrivals a recipient gets for a category, by
	// category key.
	Throttle map[string]Throttle
	// BroadcastNotifications broadcasts new notifications to the recipient's open pages.
	BroadcastNotifications bool
	// BroadcastChanges broadcasts changes, such as a read notification, to the recipient's other
	// pages.
	BroadcastChanges bool
	// BroadcastAnnouncements broadcasts published announcements on AnnouncementsChannel.
	BroadcastAnnouncements bool

	// Preferences are the categories and channels that users turn on and off on their settings
	// page.
	Preferences Preferences

	// DigestInboxURL is the page with every notification, such as "/notifications", which the
	// digest mail's button opens. Empty leaves the button out.
	DigestInboxURL string
	// DigestPreferencesURL is the page where users change their preferences, which the digest
	// mail's footer links to. Empty leaves the link out.
	DigestPreferencesURL string
	// DigestMail changes the digest mail of a user, a *U of the package's user type, before it's
	// sent, such as its subject, its links or its views.
	DigestMail func(ctx context.Context, user any, mail *DigestMail) error
	// DigestMessage returns the digest message of a channel other than mail that digests hold,
	// such as an sms.Text for "sms", with the user's held notifications, oldest first. The digest
	// sends it in the Channels of its messages.
	DigestMessage func(ctx context.Context, user any, channel string, items []DigestItem) (any, error)

	// Push sends notifications to the devices of their recipients with Web Push, once it's
	// enabled.
	Push PushConfig
}

// Tab is a custom tab of the notification center that lists the notifications of a category, or
// with given data.
type Tab struct {
	// Key identifies the tab, with letters, digits, dashes and underscores. The built-in tab
	// names all, unread, archived and snoozed are reserved.
	Key string
	// Label is the tab's label, or its translation key.
	Label string
	// Category is the category the tab lists, or empty for every category.
	Category string
	// Data are the Message.Data values a notification needs to show in the tab. Keys hold letters,
	// digits and underscores, and values are strings, numbers or booleans.
	Data map[string]any
}

// FilterCategory is a category button below the notification center's tabs.
type FilterCategory struct {
	// Key is the category key, as in Message.Category.
	Key string
	// Label is the button's label, or its translation key. Empty uses the label of the preference
	// category with this key, or the key itself.
	Label string
}

// Throttle is the most notifications of a category that alert a recipient within a window. The
// notifications past the limit are stored without a toast or real-time arrival.
type Throttle struct {
	// Limit is the number of notifications that alert the recipient within Per.
	Limit int
	// Per is the length of the window.
	Per time.Duration
}

// DefaultConfig returns the defaults of the package's settings, which match Laravel PHP's.
func DefaultConfig() Config {
	return Config{
		FlashKey:    "inertiaui",
		Prefix:      DefaultPrefix,
		PerPage:     20,
		PruneAfter:  90 * 24 * time.Hour,
		Actions:     []string{"snooze", "archive", "mute"},
		Selectable:  true,
		Preferences: DefaultPreferences(),
		Push:        defaultPush(),
	}
}

// offers reports whether users may take this action, such as "archive".
func (c Config) offers(action string) bool {
	return slices.Contains(c.Actions, action)
}

// validate reports the first invalid setting.
func (c Config) validate() error {
	if c.FlashKey == "" {
		return errors.New("notifications: FlashKey can't be empty")
	}
	if !strings.HasPrefix(c.Prefix, "/") || strings.HasPrefix(c.Prefix, "//") ||
		strings.ContainsAny(c.Prefix, "{}?#\\ \t\r\n") {
		return fmt.Errorf("notifications: the Prefix %q must be a static, absolute URL path", c.Prefix)
	}
	if c.PerPage < 1 || c.PerPage > 100 {
		return fmt.Errorf("notifications: PerPage must be from 1 to 100, %d given", c.PerPage)
	}
	if c.PruneAfter < 0 {
		return errors.New("notifications: PruneAfter can't be negative")
	}
	for _, action := range c.Actions {
		if !slices.Contains([]string{"snooze", "archive", "mute", "delete"}, action) {
			return fmt.Errorf("notifications: the action %q isn't snooze, archive, mute or delete", action)
		}
	}
	keys := map[string]bool{}
	for _, tab := range c.Tabs {
		if !validKey(tab.Key, true) || slices.Contains([]string{"all", "unread", "archived", "snoozed"}, tab.Key) || keys[tab.Key] {
			return fmt.Errorf("notifications: the tab key %q is reserved, repeated, or holds characters other than letters, digits, dashes and underscores", tab.Key)
		}
		keys[tab.Key] = true
		for key, value := range tab.Data {
			if !validKey(key, false) {
				return fmt.Errorf("notifications: the data key %q of the tab %q holds characters other than letters, digits and underscores", key, tab.Key)
			}
			if !scalar(value) {
				return fmt.Errorf("notifications: the data value of %q in the tab %q isn't a string, number or boolean", key, tab.Key)
			}
		}
	}
	for category, throttle := range c.Throttle {
		if throttle.Limit < 1 || throttle.Per < time.Second {
			return fmt.Errorf("notifications: the throttle of %q needs a Limit of at least 1 and a Per of at least a second", category)
		}
	}
	if err := c.Push.validate(); err != nil {
		return err
	}

	return c.Preferences.validate()
}

// validKey reports whether key holds only ASCII letters, digits and underscores, and dashes when
// dashes is set.
func validKey(key string, dashes bool) bool {
	if key == "" {
		return false
	}
	for _, c := range []byte(key) {
		if !(c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c >= '0' && c <= '9' || c == '_' || dashes && c == '-') {
			return false
		}
	}

	return true
}

// scalar reports whether value is a string, a number or a boolean.
func scalar(value any) bool {
	switch value.(type) {
	case string, bool, int, int8, int16, int32, int64, uint, uint8, uint16, uint32, uint64, float32, float64:
		return true
	default:
		return false
	}
}

// Package is the Inertia Notifications package for users of type U, such as models.User. Make it
// with New.
type Package[U auth.Authenticatable] struct {
	configure []func(cfg *Config)
}

// New returns the package for users of type U, which receive notifications and read the
// notification center. Install it in the Packages of laravel.Options:
//
//	Packages: []laravel.Package{notifications.New[models.User]()},
//
// Each configure function changes the settings after DefaultConfig:
//
//	notifications.New[models.User](func(cfg *notifications.Config) {
//		cfg.Actions = append(cfg.Actions, "delete")
//	})
//
// A user's notifications are stored under the model's morph name and ID. A user model with an
// InboxRoute method, which returns a [Route], scopes its notification center to a team or
// tenant and lists the announcement audiences it belongs to.
func New[U auth.Authenticatable](configure ...func(cfg *Config)) *Package[U] {
	return &Package[U]{configure: configure}
}

// Register installs the package in an application: its routes, middleware, migrations, inbox
// notification channel, broadcast channel and console commands.
func (p *Package[U]) Register(app *laravel.Registrar) error {
	cfg := DefaultConfig()
	cfg.Connection = app.Env().String("INERTIA_NOTIFICATIONS_DB_CONNECTION", cfg.Connection)
	pushFromEnv(&cfg, app.Env())
	for _, change := range p.configure {
		change(&cfg)
	}
	if _, ok := app.Config().Database.Connections[cfg.Connection]; cfg.Connection != "" && !ok {
		return fmt.Errorf("notifications: the Connection %q, which INERTIA_NOTIFICATIONS_DB_CONNECTION sets by default, isn't a connection in config.Database.Connections", cfg.Connection)
	}
	cfg.Prefix = strings.TrimRight(cfg.Prefix, "/")
	if cfg.Prefix == "" {
		cfg.Prefix = "/"
	}
	if err := pushForTests(&cfg, app.Config()); err != nil {
		return err
	}
	if err := cfg.validate(); err != nil {
		return err
	}

	c := &center{config: cfg, kind: model.MorphName[U](), toasts: &recording.Toasts{}}
	recipientOf := func(user *U) recipient {
		to := recipient{kind: c.kind, id: fmt.Sprint(model.Keys([]U{*user})[0])}
		if router, ok := any(user).(interface{ InboxRoute() Route }); ok {
			route := router.InboxRoute()
			to.context, to.audiences = route.Context, route.Audiences
			to.preferenceCategories = route.PreferenceCategories
		}

		return to
	}
	c.current = func(ctx context.Context) (recipient, bool) {
		if auth.ID(ctx) == "" {
			return recipient{}, false
		}

		return recipientOf(auth.User[U](ctx)), true
	}
	c.recipientOf = func(user any) (recipient, error) {
		switch user := user.(type) {
		case *U:
			if user != nil {
				return recipientOf(user), nil
			}
		case U:
			return recipientOf(&user), nil
		}

		return recipient{}, fmt.Errorf("notifications: the notification center's users are a *%s, not a %T", typeName[U](), user)
	}
	c.userOf = func(ctx context.Context, to recipient) (context.Context, any, error) {
		if to.kind != c.kind {
			return ctx, nil, fmt.Errorf("notifications: the recipient %s isn't a %s", to.channel(), c.kind)
		}
		user, err := model.Find[U](ctx, to.id)
		if err != nil {
			return ctx, nil, err
		}

		return auth.WithUser(ctx, &user), &user, nil
	}
	if err := registerDigests[U](app, c); err != nil {
		return err
	}

	c.dispatch = func(ctx context.Context, user any, e preferenceEvent) error {
		var u *U
		switch user := user.(type) {
		case *U:
			u = user
		case U:
			u = &user
		default:
			u = auth.User[U](ctx)
		}
		switch e.kind {
		case "paused":
			return event.Dispatch(ctx, Paused[U]{User: u, Until: e.until})
		case "resumed":
			return event.Dispatch(ctx, Resumed[U]{User: u})
		}

		return event.Dispatch(ctx, PreferencesChanged[U]{
			User: u, Categories: e.categories, Channels: e.channels, Frequencies: e.frequencies, NotificationHours: e.hours,
		})
	}

	app.Services(c)
	app.Services(c.toasts)
	app.Services(&recording.Inbox{Items: c.items})
	app.Migrations(migrations(cfg.Connection)...)
	app.Middleware(func(m *laravel.Middleware) { m.Web.Append(toastMiddleware{}) })
	app.Web(func(route *routing.Router, _ *config.Config) { c.routes(route) })
	app.Channels(func(channel *routing.Channels) {
		channel.Private(c.kind+".{id}", func(r *web.Request, user *U) (bool, error) {
			return recipientOf(user).id == r.PathValue("id"), nil
		})
		if cfg.BroadcastAnnouncements {
			channel.Private(AnnouncementsChannel, func(*web.Request, *U) (bool, error) { return true, nil })
		}
	})
	app.NotificationChannels(notification.NewChannel(ChannelName, func(user *U) deliveryRoute {
		return routeTo(recipientOf(user))
	}, c.send))
	app.Commands(&unsnoozeCommand{}, &pruneCommand{}, &sendDigestsCommand{})
	app.Schedule(scheduleCommands)

	return c.registerPush(app)
}

func typeName[U any]() string {
	var zero U

	return strings.TrimPrefix(fmt.Sprintf("%T", zero), "*")
}

// center is the notification center of one application: its settings and the hooks that find
// the recipient of a user.
type center struct {
	config Config
	// kind is the morph name of the user model, such as "user".
	kind string
	// current returns the recipient of the request's signed-in user, and false for a guest.
	current func(ctx context.Context) (recipient, bool)
	// recipientOf returns the recipient of a user, which may be a U or a *U.
	recipientOf func(user any) (recipient, error)
	// userOf loads the user of a recipient from the database, as a *U, and returns ctx with them as
	// its signed-in user, for work outside their requests. A deleted user gives an error that
	// db.IsNotFound reports.
	userOf func(ctx context.Context, to recipient) (context.Context, any, error)
	// sendDigest sends a user that userOf loaded the Digest of a channel, with its mail or message.
	sendDigest func(ctx context.Context, user any, channel string, items []DigestItem, message any) error
	// digestLease is how long a run of the digest command claims a batch before another run may
	// take it over, unless the run extends it.
	digestLease time.Duration
	// toasts records the toasts the application delivers while a test records them.
	toasts *recording.Toasts
	// dispatch dispatches the event of a preference change for a user, which may be a U, a *U,
	// or nil for the signed-in user.
	dispatch func(ctx context.Context, user any, e preferenceEvent) error
	// push sends the pushes, or is nil while push is off.
	push *pusher
}

// centerOf returns the notification center of ctx's application. It panics when the application
// didn't install the package.
func centerOf(ctx context.Context) *center {
	c, ok := lookupCenter(ctx)
	if !ok {
		panic("notifications: install notifications.New() in the Packages of laravel.Options")
	}

	return c
}

// lookupCenter returns the notification center of ctx's application, and whether it installed
// the package.
func lookupCenter(ctx context.Context) (c *center, ok bool) {
	defer func() {
		if recover() != nil {
			c, ok = nil, false
		}
	}()

	return laravel.ServicesOf[*center](ctx), true
}
