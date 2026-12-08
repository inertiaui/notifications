package notifications_test

import (
	"fmt"
	"net/http/httptest"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/crypt"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	notifications "github.com/inertiaui/notifications/go"
)

func Example() {
	app, err := laravel.New(laravel.Options{
		Env:      config.NewEnv(map[string]string{"APP_KEY": crypt.GenerateKey(crypt.AES256CBC)}),
		Packages: []laravel.Package{notifications.New[User]()},
		Routes: laravel.Routes{API: func(route *routing.Router, _ *config.Config) {
			route.Post("/links/{link}/copy", func(r *web.Request) *web.Response {
				return notifications.WithToasts(r, web.JSON(map[string]bool{"copied": true}),
					notifications.Success("Link copied").Duration(2*time.Second),
				)
			})
		}},
	})
	if err != nil {
		panic(err)
	}
	defer app.Close()

	response := httptest.NewRecorder()
	app.ServeHTTP(response, httptest.NewRequest("POST", "http://localhost/api/links/7/copy", nil))

	for _, toast := range notifications.ToastsInHeader(response.Header()) {
		fmt.Println(toast["type"], toast["title"], toast["duration"])
	}
	// Output: success Link copied 2000
}

func ExampleToast_Flash() {
	update := func(r *web.Request) *web.Response {
		// Save the profile...

		notifications.Success("Profile saved").
			Description("Your changes are live.").
			Action(notifications.NewAction("View profile").URL("/profile")).
			Flash(r)

		return web.Back()
	}
	_ = update
}

func ExampleMessage() {
	message := notifications.Message{
		Title:    "Invoice :number paid",
		Replace:  map[string]any{"number": "INV-7"},
		URL:      "/invoices/7",
		Category: "billing",
		Toast:    notifications.ToastSuccess,
		Actions: []*notifications.Action{
			notifications.NewAction("Download receipt").URL("/invoices/7/receipt"),
		},
	}

	fmt.Println(message.Validate())
	// Output: <nil>
}
