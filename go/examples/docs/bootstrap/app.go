// Package bootstrap configures the application that the docs examples belong to.
package bootstrap

import (
	notifications "github.com/inertiaui/notifications/go"
	laravel "go.laravel.com"

	"app/models"
)

func Options() laravel.Options {
	return laravel.Options{
		Packages: []laravel.Package{notifications.New[models.User]()},
	}
}
