package notifications

import (
	"context"

	"go.laravel.com/auth"
	"go.laravel.com/inertia"
	"go.laravel.com/pagination"
	"go.laravel.com/web"
)

// PageOption changes the page that [Page] returns.
type PageOption func(o *listOptions)

// PerPage sets how many notifications a page of the list loads, from 1 to 100, in place of the
// configured PerPage. It panics outside that range.
func PerPage(count int) PageOption {
	if count < 1 || count > 100 {
		panic("notifications: PerPage takes a page size from 1 to 100")
	}

	return func(o *listOptions) { o.perPage = count }
}

// Page returns the props of a page that lists every notification of the signed-in user, which
// the NotificationList component shows with Inertia's infinite scroll. Render it from a route
// that only signed-in users reach:
//
//	route.Get("/notifications", func(r *web.Request) *web.Response {
//		return inertia.Render("Notifications", notifications.Page(r))
//	})
//
// The props are "filter" and "category", read from the query string, and the "notifications"
// scroll prop, which loads only when the page or a partial reload asks for it. A filter that
// doesn't exist lists every notification. Pass more props to inertia.Render next to these.
func Page(r *web.Request, options ...PageOption) inertia.Props {
	c := centerOf(r)
	list, ok := c.listOptions(r.URL.Query())
	if !ok {
		list.filter, list.tabCategory, list.tabData = "all", "", nil
	}
	for _, option := range options {
		option(&list)
	}

	return inertia.Props{
		"filter":   list.filter,
		"category": nullable(list.category),
		"notifications": inertia.Scroll(inertia.Func(func(ctx context.Context) (any, error) {
			to, ok := c.current(ctx)
			if !ok {
				return nil, auth.ErrUnauthenticated
			}
			s, err := c.scopeOf(ctx, to)
			if err != nil {
				return nil, err
			}
			p, err := page(ctx, s, list)

			return scrollPage(p), err
		})),
	}
}

// scrollPage is a page of the list as Inertia's infinite scroll reads it.
type scrollPage inboxPage

// MarshalJSON writes the notifications under data, with the cursors of the pages around it.
func (p scrollPage) MarshalJSON() ([]byte, error) {
	return ordered{{"data", p.items}, {"prev_cursor", p.previousCursor}, {"next_cursor", p.nextCursor}}.MarshalJSON()
}

// ScrollMetadata returns the cursors of the pages around this one. The first page is page 1, as
// on a cursor paginator of Laravel Go.
func (p scrollPage) ScrollMetadata() pagination.ScrollMetadata {
	current := p.cursor
	if current == nil {
		current = 1
	}

	return pagination.ScrollMetadata{PageName: "cursor", PreviousPage: p.previousCursor, CurrentPage: current, NextPage: p.nextCursor}
}

// Counts are a user's unread and unseen notifications, with the announcements they see, without
// the archived and snoozed ones.
type Counts struct {
	// Unread is the number of unread notifications.
	Unread int
	// Unseen is the number of notifications the user hasn't seen in a list yet.
	Unseen int
	// Categories holds the unread notifications by category, for the categories that have any.
	Categories map[string]int
}

// CountsOf returns the counts of a user's notification center, in the context of their
// InboxRoute.
func CountsOf(ctx context.Context, user any) (Counts, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return Counts{}, err
	}

	return c.countsOf(ctx, to)
}

// countsOf returns the counts of a recipient's notification center.
func (c *center) countsOf(ctx context.Context, to recipient) (Counts, error) {
	s, err := c.scopeOf(ctx, to)
	if err != nil {
		return Counts{}, err
	}
	counted, err := countsOf(ctx, s)
	if err != nil {
		return Counts{}, err
	}
	out := Counts{Unread: int(counted.unread), Unseen: int(counted.unseen), Categories: map[string]int{}}
	for category, unread := range counted.categories {
		out.Categories[category] = int(unread)
	}

	return out, nil
}

// MarkAsRead marks a user's notification as read and seen, such as when they follow its link from
// an email, and reports whether it was unread. With BroadcastChanges on, the user's open panels
// show it as read right away. A notification that another user owns, or that doesn't exist,
// reports false.
func MarkAsRead(ctx context.Context, user any, id string) (bool, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return false, err
	}
	s, err := c.scopeOf(ctx, to)
	if err != nil {
		return false, err
	}
	_, change, err := readPersonal(ctx, s, id)
	if err != nil || change == nil {
		return false, err
	}
	_, err = c.changed(ctx, to, s, change)

	return true, err
}
