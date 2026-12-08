// Package notifications holds the notifications that the docs examples send.
package notifications

import (
	"strconv"

	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/notification"

	"app/models"
)

type InvoicePaid struct {
	Invoice models.Invoice
}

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
