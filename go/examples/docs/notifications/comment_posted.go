package notifications

import (
	"context"
	notifications "github.com/inertiaui/notifications/go"
	"go.laravel.com/notification"

	"app/models"
)

// CommentPosted tells the author of a post about a comment. Its mail job passes the same Message,
// with its ID, to notifications.Decide.
type CommentPosted struct {
	ID string
}

// Message is the comment's message in the notification center.
func (n CommentPosted) Message() notifications.Message {
	return notifications.Message{
		ID:       n.ID,
		Title:    "Sophie commented on your post",
		URL:      "/posts/1",
		Category: "comments",
	}
}

func (n CommentPosted) Messages(ctx context.Context, user *models.User) (notification.Messages, error) {
	return notification.Messages{Channels: []any{n.Message()}}, nil
}
