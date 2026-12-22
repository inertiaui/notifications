// Command laravel is a Laravel Go application that serves the Inertia Notifications demo with the
// Vue components: an account, a notification that arrives with a toast, the inbox page and the
// preferences. The browser tests in browser/ run against it.
package main

import (
	"context"
	"embed"
	"io/fs"
	"net/http"
	"strconv"
	"time"

	notifications "github.com/inertiaui/notifications/go"
	laravel "go.laravel.com"
	"go.laravel.com/auth"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/hash"
	"go.laravel.com/inertia"
	"go.laravel.com/model"
	"go.laravel.com/notification"
	"go.laravel.com/routing"
	"go.laravel.com/schema"
	"go.laravel.com/validation"
	"go.laravel.com/validation/rule"
	"go.laravel.com/web"
)

//go:embed views
var files embed.FS

var views, _ = fs.Sub(files, "views")

// User signs in with an email address and receives the demo notifications.
type User struct {
	ID            int64     `json:"id"`
	Email         string    `json:"email"`
	Password      string    `json:"-"`
	RememberToken *string   `json:"-"`
	CreatedAt     time.Time `json:"created_at"`
	UpdatedAt     time.Time `json:"updated_at"`
}

func (u User) AuthIdentifier() string {
	return strconv.FormatInt(u.ID, 10)
}

func (u User) AuthPassword() string {
	return u.Password
}

func (u User) AuthRememberToken() string {
	if u.RememberToken == nil {
		return ""
	}

	return *u.RememberToken
}

func main() {
	laravel.Run(options())
}

func options() laravel.Options {
	return laravel.Options{
		Packages: []laravel.Package{notifications.New[User](func(cfg *notifications.Config) {
			cfg.BroadcastNotifications = true
			cfg.BroadcastChanges = true
			cfg.Preferences.Categories = []notifications.Category{
				{Key: "updates", Label: "Updates", Channels: []string{"inbox"}},
			}
		})},
		// The demo keeps its users and notifications in a SQLite file, unless DATABASE_URL names
		// another database.
		Configure: func(cfg *config.Config, _ *config.Env) {
			if cfg.Database.URL == "" {
				cfg.Database.URL = "sqlite:notifications-demo.sqlite"
			}
		},
		Drivers:    []db.Driver{sqlite.Driver},
		Views:      views,
		Migrations: []db.Migration{{Name: "2026_01_01_000000_create_users_table", Run: createUsersTable}},
		Routes:     laravel.Routes{Web: routes},
		Middleware: func(m *laravel.Middleware, _ *config.Config) {
			m.Web.Append(auth.Session[User]{}, inertia.Middleware{Share: share})
		},
	}
}

func createUsersTable(ctx context.Context) error {
	return schema.Create(ctx, "users", func(table *schema.Blueprint) {
		table.ID()
		table.String("email").Unique()
		table.String("password")
		table.RememberToken()
		table.Timestamps()
	})
}

func share(r *web.Request) (inertia.Props, error) {
	return inertia.Props{
		notifications.Prop: notifications.Shared(r),
	}, nil
}

func routes(route *routing.Router, _ *config.Config) {
	route.Inertia("/", "Home")
	route.Post("/register", register)
	route.Post("/login", login)
	route.Post("/logout", logout)
	route.Get("/toast", flashToast)
	route.Middleware(auth.Authenticate{}).Group(func(route *routing.Router) {
		route.Post("/notify", notify)
		route.Get("/notifications", func(r *web.Request) *web.Response {
			return inertia.Render("Notifications", notifications.Page(r))
		})
	})
}

// credentials are the email address and password of the sign-in form.
type credentials struct {
	Email    string `json:"email" transform:"lowercase"`
	Password string `json:"password"`
}

func (f *credentials) Rules() validation.Rules {
	return validation.For(f,
		rule.Field(&f.Email, rule.Required, rule.Email),
		rule.Field(&f.Password, rule.Required, rule.Min(8), hash.Password),
	)
}

// signUp are the credentials of a new account, whose email address no other account has.
type signUp struct {
	Email    string `json:"email" transform:"lowercase"`
	Password string `json:"password"`
}

func (f *signUp) Rules() validation.Rules {
	return validation.For(f,
		rule.Field(&f.Email, rule.Required, rule.Email, model.Unique[User]()),
		rule.Field(&f.Password, rule.Required, rule.Min(8), hash.Password),
	)
}

func register(r *web.Request) *web.Response {
	form, err := r.Validate[signUp]()
	if err != nil {
		return web.Fail(err)
	}
	hashed, err := hash.Make(r, form.Password)
	if err != nil {
		return web.Fail(err)
	}
	if err := model.Create(r, &User{Email: form.Email, Password: hashed}); err != nil {
		return web.Fail(err)
	}

	return web.NoContent().WithStatus(http.StatusCreated)
}

func login(r *web.Request) *web.Response {
	form, err := r.Validate[credentials]()
	if err != nil {
		return web.Fail(err)
	}
	if err := auth.Attempt(r, form.Email, form.Password, false); err != nil {
		return web.Fail(err)
	}

	return web.NoContent()
}

func logout(r *web.Request) *web.Response {
	if err := auth.Logout(r); err != nil {
		return web.Fail(err)
	}

	return web.NoContent()
}

// demoNotification is the notification that the Send notification button sends.
type demoNotification struct{}

func (demoNotification) Messages(context.Context, *User) (notification.Messages, error) {
	return notification.Messages{
		Channels: []any{notifications.Message{
			Type:     "demo",
			Title:    "Your Laravel notification arrived",
			Category: "updates",
			Toast:    notifications.ToastSuccess,
		}},
	}, nil
}

func notify(r *web.Request) *web.Response {
	if err := notification.Send(r, demoNotification{}, auth.User[User](r)); err != nil {
		return web.Fail(err)
	}

	return web.Redirect("/notifications")
}

// flashToast flashes a toast, then redirects, so the next full page load shows it.
func flashToast(r *web.Request) *web.Response {
	notifications.Success("Welcome back").Flash(r)

	return web.Redirect("/")
}
