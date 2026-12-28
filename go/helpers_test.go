package notifications_test

import (
	"cmp"
	"context"
	"encoding/json/v2"
	"os"
	"strconv"
	"testing"
	"testing/fstest"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/auth"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/mysql"
	"go.laravel.com/db/postgres"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/inertia"
	"go.laravel.com/laraveltest"
	"go.laravel.com/notification"
	"go.laravel.com/routing"
	"go.laravel.com/schema"
	"go.laravel.com/web"

	notifications "github.com/inertiaui/notifications/go"
)

// The tests run on an in-memory SQLite database, or on the database in TEST_DATABASE_URL, such
// as postgres://postgres:postgres@127.0.0.1/notifications.

// User receives notifications. Its InboxRoute scopes its notification center to its team, when
// it has one.
type User struct {
	ID                   int64     `json:"id"`
	Name                 string    `json:"name"`
	Email                string    `json:"email"`
	Password             string    `json:"-"`
	RememberToken        *string   `json:"-"`
	TeamID               *int64    `json:"team_id"`
	CreatedAt            time.Time `json:"created_at"`
	UpdatedAt            time.Time `json:"updated_at"`
	PreferenceCategories []string  `json:"-" db:"-"`
}

func (u User) AuthIdentifier() string {
	return strconv.FormatInt(u.ID, 10)
}

func (u User) AuthPassword() string {
	return u.Password
}

func (u User) AuthRememberToken() string {
	return ""
}

func (u User) InboxRoute() notifications.Route {
	route := notifications.Route{Audiences: []string{"customers"}, PreferenceCategories: u.PreferenceCategories}
	if u.TeamID == nil {
		return route
	}
	route.Context = "team-" + strconv.FormatInt(*u.TeamID, 10)

	return route
}

var views = fstest.MapFS{
	"app.html": {Data: []byte(`<!doctype html><html><head>{{.Head}}</head><body>{{.Body}}</body></html>`)},
}

// sent is a notification whose inbox message the test chooses.
type sent struct {
	message notifications.Message
}

func (n sent) Messages(context.Context, *User) (notification.Messages, error) {
	return notification.Messages{Channels: []any{n.message}}, nil
}

// options returns the application of the tests, with the package configured by configure and
// the routes of routes.
func options(routes func(route *routing.Router), configure ...func(cfg *notifications.Config)) laravel.Options {
	return laravel.Options{
		Packages: []laravel.Package{notifications.New[User](configure...)},
		Drivers:  []db.Driver{sqlite.Driver, postgres.Driver, mysql.Driver},
		Views:    views,
		Migrations: []db.Migration{{
			Name: "0001_01_01_000000_create_users_table",
			Run: func(ctx context.Context) error {
				return schema.Create(ctx, "users", func(table *schema.Blueprint) {
					table.ID()
					table.String("name")
					table.String("email")
					table.String("password")
					table.String("remember_token").Nullable()
					table.BigInteger("team_id").Nullable()
					table.Timestamps()
				})
			},
		}},
		Routes: laravel.Routes{Web: func(route *routing.Router, _ *config.Config) {
			if routes != nil {
				routes(route)
			}
		}},
		Middleware: func(m *laravel.Middleware, _ *config.Config) {
			m.Web.Append(auth.Session[User]{}, inertia.Middleware{Share: func(r *web.Request) (inertia.Props, error) {
				return inertia.Props{notifications.Prop: notifications.Shared(r)}, nil
			}})
		},
	}
}

// newClient returns a test client of the application, with a database.
func newClient(t *testing.T, routes func(route *routing.Router), configure ...func(cfg *notifications.Config)) *laraveltest.Client {
	t.Helper()

	return laraveltest.New(t, options(routes, configure...),
		laraveltest.Env(map[string]string{"DATABASE_URL": cmp.Or(os.Getenv("TEST_DATABASE_URL"), "sqlite::memory:")}),
		laraveltest.RefreshDatabase,
	)
}

// newUser saves a user.
func newUser(t *testing.T, client *laraveltest.Client, name string) User {
	t.Helper()

	user := User{Name: name, Email: name + "@example.com", Password: "secret"}
	id, err := db.Table("users").InsertGetID(client.Context(), db.Values{
		"name": user.Name, "email": user.Email, "password": user.Password,
		"created_at": time.Now(), "updated_at": time.Now(),
	})
	if err != nil {
		t.Fatal(err)
	}
	user.ID = id

	return user
}

// send sends the message to the user's notification center.
func send(t *testing.T, ctx context.Context, user *User, message notifications.Message) {
	t.Helper()

	if err := notification.Send(ctx, sent{message}, user); err != nil {
		t.Fatal(err)
	}
}

// decode decodes a response body as JSON.
func decode(t *testing.T, body []byte) map[string]any {
	t.Helper()

	var decoded map[string]any
	if err := json.Unmarshal(body, &decoded); err != nil {
		t.Fatalf("%v: %s", err, body)
	}

	return decoded
}

// fixture reads a shared fixture of tests/Fixtures.
func fixture(t *testing.T, name string) map[string]any {
	t.Helper()

	body, err := os.ReadFile("../tests/Fixtures/" + name)
	if err != nil {
		t.Fatal(err)
	}

	return decode(t, body)
}
