package notifications

import (
	"cmp"
	"context"
	"errors"
	"time"

	"go.laravel.com/db"
)

// Notification is a notification or announcement in a user's notification center, as [Find] and
// [FindByKey] return it. Its methods change it for that user. With BroadcastChanges on, the
// user's open panels show each change right away.
type Notification struct {
	// ID identifies the notification.
	ID string
	// Type is the notification type, such as "invoice-paid", or "announcement".
	Type string
	// Message is the stored message, with its title and texts untranslated.
	Message Message
	// Announcement reports whether the notification is an announcement, which every user of its
	// audience shares.
	Announcement bool
	// CreatedAt is when the notification arrived, or when a later one collapsed into it or
	// replaced it.
	CreatedAt time.Time
	// ReadAt is when the user read the notification, or nil.
	ReadAt *time.Time
	// SeenAt is when the user first saw the notification in a list, or nil.
	SeenAt *time.Time
	// ArchivedAt is when the user archived the notification, or nil.
	ArchivedAt *time.Time
	// SnoozedUntil is the end of the notification's snooze, or nil.
	SnoozedUntil *time.Time
	// Result is the result that a completed action or Complete saved, untranslated, or empty.
	Result string

	center *center
	to     recipient
}

// Find returns a user's notification or announcement with this ID, in the context of their
// InboxRoute. A notification that another user owns, or that doesn't exist, returns an error
// that db.IsNotFound reports, and that web.Fail answers with a 404:
//
//	notification, err := notifications.Find(r, &user, id)
//	if err != nil {
//		return web.Fail(err)
//	}
//
//	err = notification.Archive(r)
func Find(ctx context.Context, user any, id string) (*Notification, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return nil, err
	}
	n := &Notification{ID: id, center: c, to: to}

	return n, n.refresh(ctx)
}

// FindByKey returns a user's notification that was sent with this Key or Once key, as Find
// returns it by its ID. A user holds at most one notification under a key. A key that the user
// holds no notification under gives an error that db.IsNotFound reports:
//
//	if _, err := notifications.UpdateFor(r, &user, "export-7", ready); err != nil {
//		return web.Fail(err)
//	}
//
//	export, err := notifications.FindByKey(r, &user, "export-7")
func FindByKey(ctx context.Context, user any, key string) (*Notification, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return nil, err
	}
	ids, err := db.Table("iun_items").WhereEq("owner", to.owner()).WhereEq("unique_key", key).Limit(1).Pluck[string](tables(ctx), "id")
	if err != nil {
		return nil, err
	}
	if len(ids) == 0 {
		return nil, &db.NotFoundError{Table: "iun_items"}
	}
	n := &Notification{ID: ids[0], center: c, to: to}

	return n, n.refresh(ctx)
}

// refresh reads the notification again.
func (n *Notification) refresh(ctx context.Context) error {
	s, err := n.center.scopeOf(ctx, n.to)
	if err != nil {
		return err
	}
	it, err := getItem(ctx, s, n.ID, now(ctx))
	if err != nil {
		return err
	}
	if it == nil {
		return &db.NotFoundError{Table: "iun_items"}
	}
	n.Type, n.Message, n.Announcement = it.kind, it.message, it.announcement
	n.CreatedAt = time.Unix(it.created, 0)
	n.ReadAt, n.SeenAt = timeOf(it.state.read), timeOf(it.state.seen)
	n.ArchivedAt, n.SnoozedUntil = timeOf(it.state.archived), timeOf(it.state.snoozed)
	n.Result, _ = it.state.result["label"].(string)

	return nil
}

// timeOf returns the time of Unix seconds, or nil.
func timeOf(seconds *int64) *time.Time {
	if seconds == nil {
		return nil
	}
	at := time.Unix(*seconds, 0)

	return &at
}

// change applies a mutation, broadcasts it to the user's panels and reads the notification again.
func (n *Notification) change(ctx context.Context, m mutation) error {
	s, err := n.center.scopeOf(ctx, n.to)
	if err != nil {
		return err
	}
	change, err := mutate(ctx, s, n.ID, m)
	if err != nil {
		return err
	}
	if change == nil {
		return &db.NotFoundError{Table: "iun_items"}
	}
	if _, err := n.center.changed(ctx, n.to, s, change); err != nil {
		return err
	}
	if m.action == "delete" {
		return nil
	}

	return n.refresh(ctx)
}

// MarkAsRead marks the notification as read, and as seen.
func (n *Notification) MarkAsRead(ctx context.Context) error {
	return n.change(ctx, mutation{action: "read"})
}

// MarkAsUnread marks the notification as unread.
func (n *Notification) MarkAsUnread(ctx context.Context) error {
	return n.change(ctx, mutation{action: "unread"})
}

// MarkAsSeen marks the notification as seen, which lowers the unseen count without reading it.
func (n *Notification) MarkAsSeen(ctx context.Context) error {
	return n.change(ctx, mutation{action: "seen"})
}

// Archive moves the notification to the archived tab.
func (n *Notification) Archive(ctx context.Context) error {
	return n.change(ctx, mutation{action: "archive"})
}

// Unarchive moves the notification out of the archived tab.
func (n *Notification) Unarchive(ctx context.Context) error {
	return n.change(ctx, mutation{action: "unarchive"})
}

// Snooze hides the notification until a time. Then the inertia-notifications:unsnooze command
// brings it back to the top of the list, unread.
func (n *Notification) Snooze(ctx context.Context, until time.Time) error {
	return n.change(ctx, mutation{action: "snooze", until: until.Unix()})
}

// Unsnooze ends the notification's snooze right away.
func (n *Notification) Unsnooze(ctx context.Context) error {
	return n.change(ctx, mutation{action: "unsnooze"})
}

// Complete shows a result, such as "Approved", in place of the notification's actions. The
// result may be a translation key with the values of its placeholders. An announcement can't
// have a result.
func (n *Notification) Complete(ctx context.Context, result string, replace ...map[string]any) error {
	return n.change(ctx, mutation{action: "result", result: resultOf(result, replace)})
}

// RevertResult removes the result, so the notification shows its actions again.
func (n *Notification) RevertResult(ctx context.Context) error {
	return n.change(ctx, mutation{action: "result"})
}

// Delete deletes the notification for good, or dismisses an announcement for the user.
func (n *Notification) Delete(ctx context.Context) error {
	return n.change(ctx, mutation{action: "delete"})
}

// resultOf returns the saved result of a text, with the values of its placeholders.
func resultOf(text string, replace []map[string]any) map[string]any {
	var values any
	if len(replace) > 0 && len(replace[0]) > 0 {
		values = replace[0]
	}

	return map[string]any{"label": text, "translate": values}
}

// Complete shows a result, such as "Approved by :name", in place of the actions of every user's
// notification with this Key or Once key, and returns how many notifications changed. Use it
// when someone else handled what the notification asked for:
//
//	_, err := notifications.Complete(r, "expense-7", "Approved by :name", map[string]any{"name": admin.Name})
func Complete(ctx context.Context, key, result string, replace ...map[string]any) (int, error) {
	return centerOf(ctx).changeByKey(ctx, recipient{}, key, keyChange{result: resultOf(result, replace)})
}

// CompleteFor shows a result in place of the actions of the user's notifications with this key,
// as Complete does.
func CompleteFor(ctx context.Context, user any, key, result string, replace ...map[string]any) (int, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return 0, err
	}

	return c.changeByKey(ctx, to, key, keyChange{result: resultOf(result, replace)})
}

// RevertResult removes the result of every user's notification with this key, so the
// notifications show their actions again, and returns how many changed.
func RevertResult(ctx context.Context, key string) (int, error) {
	return centerOf(ctx).changeByKey(ctx, recipient{}, key, keyChange{revert: true})
}

// RevertResultFor removes the result of the user's notifications with this key, as RevertResult
// does.
func RevertResultFor(ctx context.Context, user any, key string) (int, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return 0, err
	}

	return c.changeByKey(ctx, to, key, keyChange{revert: true})
}

// Mute mutes a thread for the user, by the Group of its notifications, such as "discussion:3".
// Later notifications of the thread arrive without a toast or real-time arrival, unless they
// mention the user. With BroadcastChanges on, the user's open panels show the thread as muted.
func Mute(ctx context.Context, user any, group string) error {
	return centerOf(ctx).mute(ctx, user, group, true)
}

// Unmute unmutes a thread that Mute muted.
func Unmute(ctx context.Context, user any, group string) error {
	return centerOf(ctx).mute(ctx, user, group, false)
}

// Muted reports whether the user muted the thread.
func Muted(ctx context.Context, user any, group string) (bool, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return false, err
	}

	return muted(ctx, to.owner(), group)
}

func (c *center) mute(ctx context.Context, user any, group string, mute bool) error {
	to, err := c.recipientOf(user)
	if err != nil {
		return err
	}
	if err := write(ctx, func(ctx context.Context) error { return writeMute(ctx, to.owner(), group, mute) }); err != nil {
		return err
	}
	s, err := c.scopeOf(ctx, to)
	if err != nil {
		return err
	}
	_, err = c.changed(ctx, to, s, ordered{{"kind", "mute"}, {"group", group}, {"muted", mute}})

	return err
}

// Import stores a notification that the user received before the notification center existed,
// such as from Laravel's database notifications, without a toast or real-time arrival. The
// message's ID identifies it, so importing it again changes nothing. sentAt is when the user
// received it, and readAt is when they read it, or nil while it's unread.
func Import(ctx context.Context, user any, message Message, sentAt time.Time, readAt *time.Time) error {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return err
	}
	if message.ID == "" {
		return errors.New("notifications: an imported message needs the ID of the notification it imports")
	}
	from := &imported{sent: sentAt.Unix()}
	if readAt != nil {
		read := readAt.Unix()
		from.read = &read
	}
	m := message
	m.Collapse = 0
	_, err = record(ctx, plainScope(to.owner()), message.ID, cmp.Or(message.Type, "notification"), m, false, nil, from)

	return err
}

// CountsIn returns the counts of a user's notification center in another team or tenant than the
// one of their InboxRoute, such as for a team switcher. An empty context counts every personal
// notification.
func CountsIn(ctx context.Context, user any, context string) (Counts, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return Counts{}, err
	}
	to.context = context

	return c.countsOf(ctx, to)
}
