package notifications

import (
	"cmp"
	"context"
	"encoding/json/v2"
	"errors"
	"fmt"
	"slices"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/broadcast"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/queue"
	"go.laravel.com/str"
	"go.laravel.com/web"
)

// Decision is what an external channel, such as mail, does with a notification. [Decide] returns
// it.
type Decision string

const (
	// DecisionSend sends the notification on the channel now.
	DecisionSend Decision = "send"
	// DecisionDisabled skips the channel: the recipient turned it off for the category, muted the
	// thread, already read the notification, or already has it under its once key.
	DecisionDisabled Decision = "disabled"
	// DecisionHeld holds the notification for a digest, so don't send it now: the recipient
	// receives its category in a digest, or it arrived outside their notification hours or during
	// their pause. The inertia-notifications:send-digests command sends it with their next digest.
	DecisionHeld Decision = "held"
)

// send is the inbox channel's send function. It stores the message in the recipient's
// notification center, flashes its toast during the recipient's own request, and broadcasts its
// arrival.
func (c *center) send(ctx context.Context, route deliveryRoute, m Message) error {
	// A job that was queued before routes named their delivery keeps its own ID across retries.
	id := cmp.Or(m.ID, route.Delivery, jobID(ctx))
	_, err := c.deliver(ctx, route.recipient(), id, m)

	return err
}

// jobID returns the ID of the queued job that runs ctx, which stays the same across its retries,
// or a new UUID outside a job.
func jobID(ctx context.Context) string {
	if attempt, ok := attemptOf(ctx); ok {
		return string(attempt.ID())
	}

	return str.UUID()
}

// attemptOf returns the attempt of the queued job that runs ctx. queue.AttemptOf panics outside
// a job, and has no variant that reports it.
func attemptOf(ctx context.Context) (attempt *queue.Attempt, ok bool) {
	defer func() {
		if recover() != nil {
			attempt, ok = nil, false
		}
	}()

	return queue.AttemptOf(ctx), true
}

// threadMuted reports whether the recipient muted the message's thread. A mention or a locked
// category reaches a muted thread.
func (c *center) threadMuted(ctx context.Context, owner string, m Message) (bool, error) {
	if m.Group == "" || m.Mention || !c.config.offers("mute") {
		return false, nil
	}
	if category, ok := c.config.Preferences.category(m.Category); ok && category.Locked {
		return false, nil
	}

	return muted(ctx, owner, m.Group)
}

// deliver records a delivery in the recipient's notification center, and returns the stored item,
// or nil when the recipient turned the category off or muted the thread. A replayed delivery
// returns the stored item without alerting the recipient again.
func (c *center) deliver(ctx context.Context, to recipient, id string, m Message) (*item, error) {
	if err := m.Validate(); err != nil {
		return nil, err
	}
	owner := to.owner()
	prefs, err := c.preferencesOf(ctx, owner)
	if err != nil {
		return nil, err
	}
	if !prefs.allows(c.config.Preferences, m.Category, "inbox") {
		return nil, nil
	}
	if threadMuted, err := c.threadMuted(ctx, owner, m); err != nil || threadMuted {
		return nil, err
	}

	quiet := prefs.silences(c.config.Preferences, m.Category, date.Now(ctx))
	s := c.scopeWith(ctx, to, prefs)
	var throttle *Throttle
	if limit, ok := c.config.Throttle[m.Category]; ok && m.Category != "" {
		throttle = &limit
	}
	outcome, err := record(ctx, s, id, cmp.Or(m.Type, "notification"), m, quiet, throttle, nil)
	if err != nil {
		return nil, err
	}
	if !outcome.changed {
		// A once key the recipient already has holds another delivery, so this one isn't stored.
		if !slices.Contains(outcome.item.history.IDs, id) {
			return nil, nil
		}

		// A replay queues the push that a failed earlier attempt didn't.
		return &outcome.item, c.queuePush(ctx, to, id, prefs, s, outcome.item)
	}
	if outcome.throttled {
		return &outcome.item, nil
	}

	serialized := outcome.item.serialize(s, revision(ctx))
	if !quiet && m.Toast != "" {
		if r, ok := c.requestOf(ctx, to); ok {
			if err := c.flashInbox(r, serialized); err != nil {
				return nil, err
			}
		}
	}
	if c.config.BroadcastNotifications {
		payload := ordered{{"item", serialized}}
		if outcome.item.id != id {
			counts, err := c.countsForItem(ctx, s, outcome.item)
			if err != nil {
				return nil, err
			}
			payload = append(payload, field{"counts", counts})
		}
		c.broadcast(ctx, to.channel(), "inertiaui.inbox.arrived", payload)
	}

	return &outcome.item, c.queuePush(ctx, to, id, prefs, s, outcome.item)
}

// requestOf returns the request that ctx belongs to when the recipient is its signed-in user, so
// a delivery can flash its toast. A queued job, even on a sync queue, flashes nothing. The toast
// middleware saved the request before the application's auth.Session middleware ran, so the
// signed-in user comes from ctx, the handler's own context.
func (c *center) requestOf(ctx context.Context, to recipient) (*web.Request, bool) {
	r, ok := ctx.Value(requestKey{}).(*web.Request)
	if _, inJob := attemptOf(ctx); !ok || inJob {
		return nil, false
	}
	current, ok := c.current(ctx)

	return r, ok && current.kind == to.kind && current.id == to.id
}

// flashInbox flashes the toast of a stored notification for the next page. Its ID is the
// notification's, so the real-time toast of the same notification replaces it.
func (c *center) flashInbox(r *web.Request, serialized ordered) error {
	encoded, err := marshal(serialized)
	if err != nil {
		return err
	}
	var it map[string]any
	if err := json.Unmarshal(encoded, &it); err != nil {
		return err
	}
	kind, _ := it["toast"].(string)
	title, _ := it["title"].(string)
	id, _ := it["id"].(string)
	toast := NewToast(title).Type(ToastType(kind)).ID("inertiaui-inbox-" + id).Actions()
	body, _ := it["body"].(string)
	toast.Description(body)
	if icon, ok := it["icon"].(string); ok {
		toast.Icon(icon)
	} else {
		toast.Icon("")
	}
	actor, _ := it["actor"].(map[string]any)
	avatar, _ := actor["avatar"].(string)
	toast.Image(avatar)

	value, err := toast.wire(c.config.ToastDefaults, func(t text) string { return t.key })
	if err != nil {
		return err
	}
	if actions, _ := it["actions"].([]any); len(actions) > 0 {
		value["actions"] = actions
	} else if url, ok := it["url"].(string); ok {
		value["actions"] = []any{map[string]any{
			"label":   c.translateText(r, "View"),
			"href":    url,
			"altText": c.translateText(r, "Also in your notifications."),
		}}
	}
	c.flashToasts(r, []map[string]any{value})

	return nil
}

// countsForItem returns the counts of the scope that broadcasts about an item reach: the item's
// own context, when the scope has one.
func (c *center) countsForItem(ctx context.Context, s scope, it item) (counts, error) {
	if s.context != "" {
		s.context = it.context
	}

	return countsOf(ctx, s)
}

// broadcast sends an event to a private channel. A failure is reported, since the change it
// announces already committed.
func (c *center) broadcast(ctx context.Context, channel, event string, payload any) {
	if err := broadcast.Send(ctx, broadcast.Private(channel), event, payload); err != nil {
		laravel.Report(ctx, fmt.Errorf("notifications: broadcasting %s on %s: %w", event, channel, err))
	}
}

// changed returns the response of a change to the recipient's notification center, with their
// counts, and broadcasts it to their other sessions when BroadcastChanges is on.
func (c *center) changed(ctx context.Context, to recipient, s scope, change any) (ordered, error) {
	counts, err := countsOf(ctx, s)
	if err != nil {
		return nil, err
	}
	payload := ordered{{"change", change}, {"counts", counts}}
	if c.config.BroadcastChanges {
		c.broadcast(ctx, to.channel(), "inertiaui.inbox.changed", payload)
	}

	return payload, nil
}

// Decide decides whether an external channel, such as "mail", sends a notification to a user.
// Call it before you send the channel's message, with the Message that the notification sends to
// the notification center, and send only on DecisionSend:
//
//	decision, err := notifications.Decide(r, &user, message, "mail")
//
// It applies the user's preferences for the channel and the thread they muted. A channel in
// Preferences.DigestChannels waits while the user receives the category in a digest, outside
// their notification hours, and during their pause: Decide stores the message for the user's
// next digest and returns DecisionHeld, and the inertia-notifications:send-digests command sends
// the digest. With a Key or Once, it claims the key as the inbox delivery does, so each channel
// sends a once notification at most once. For a channel in the message's WaitingChannels, call
// Decide from a job that you queue with a delay of UnlessReadWithin: it skips the channel once the
// user read the notification or it was retracted. While the user has the notification center off
// for the category, nothing was stored to read, so the channel sends as if it didn't wait. Set the
// message's ID, such as to str.UUID(), so the inbox delivery and Decide share it. It's required
// with a Key, a Once key or a waiting channel, and a digest needs it to leave out a notification
// that was retracted since. Without one, Decide holds the message under the ID of the job that
// runs it, so give each message its own ID when one job decides for several.
//
// Decide expects the message to reach the notification center too, as it does when the
// notification's Channels hold it.
func Decide(ctx context.Context, user any, message Message, channel string) (Decision, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return "", err
	}

	return c.decide(ctx, to, message, channel)
}

func (c *center) decide(ctx context.Context, to recipient, m Message, channel string) (Decision, error) {
	if err := m.Validate(); err != nil {
		return "", err
	}
	if channel == "inbox" || channel == ChannelName || channel == "push" {
		return "", errors.New("notifications: the inbox channel decides for itself and for its push")
	}
	owner := to.owner()
	if threadMuted, err := c.threadMuted(ctx, owner, m); err != nil || threadMuted {
		return DecisionDisabled, err
	}
	_, waits := m.readDelay(channel)
	if (waits || m.Key != "" || m.Once != "") && m.ID == "" {
		return "", errors.New("notifications: Decide needs the message's ID for a Key, a Once key or a waiting channel, the same as the inbox delivery's")
	}
	prefs, err := c.preferencesOf(ctx, owner)
	if err != nil {
		return "", err
	}
	if !prefs.allows(c.config.Preferences, m.Category, channel) {
		return DecisionDisabled, nil
	}
	if !waits && m.Key == "" && m.Once == "" {
		return c.hold(ctx, to, m, channel, waits)
	}

	id := m.ID
	stored, err := lookup(ctx, owner, id)
	if err != nil {
		return "", err
	}
	switch {
	case stored != nil:
		if waits && (stored.read || stored.superseded) {
			return DecisionDisabled, nil
		}
	case waits && prefs.allows(c.config.Preferences, m.Category, "inbox"):
		// A waiting channel never sends a notification that was retracted or never stored. While
		// the user turned off the notification center for the category, no notification was
		// stored to wait for, so the channel goes on.
		return DecisionDisabled, nil
	case prefs.allows(c.config.Preferences, m.Category, "inbox"):
		// The external channel runs first, so it claims the key with the inbox delivery.
		delivered, err := c.deliver(ctx, to, id, m)
		if err != nil || delivered == nil {
			return DecisionDisabled, err
		}
	default:
		conflict, err := keyConflicts(ctx, owner, id, m)
		if err != nil || conflict {
			return DecisionDisabled, err
		}
	}

	return c.hold(ctx, to, m, channel, waits)
}

// keyConflicts reports whether the owner's row with the message's key belongs to another
// delivery that the message may not replace.
func keyConflicts(ctx context.Context, owner, id string, m Message) (bool, error) {
	key := cmp.Or(m.Key, m.Once)
	type keyed struct {
		Keyed   bool   `db:"keyed"`
		History string `db:"history"`
	}
	rows, err := db.Table("iun_items as i").Select("i.keyed", "i.history").
		WhereEq("i.owner", owner).WhereEq("i.unique_key", key).
		WhereNotExists(db.Table("iun_delivery_ids as d").WhereColumn("d.item", "=", "i.pk").WhereEq("d.delivery", id)).
		Limit(1).Get[keyed](tables(ctx))
	if err != nil || len(rows) == 0 {
		return false, err
	}
	var h history
	if err := json.Unmarshal([]byte(rows[0].History), &h); err != nil {
		return false, err
	}

	return !rows[0].Keyed || m.Key == "" || m.Once != "" && slices.Contains(h.Once, m.Once), nil
}

// Update replaces the message of every user's notification with this Key or Once key, and returns
// how many notifications changed. The notifications keep their read state, their place in the
// list, their category, group and context. With BroadcastChanges on, open panels show the new
// message right away.
func Update(ctx context.Context, key string, message Message) (int, error) {
	return centerOf(ctx).changeByKey(ctx, recipient{}, key, keyChange{update: &message})
}

// UpdateFor replaces the message of the user's notifications with this key, as Update does.
func UpdateFor(ctx context.Context, user any, key string, message Message) (int, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return 0, err
	}

	return c.changeByKey(ctx, to, key, keyChange{update: &message})
}

// Retract deletes every user's notification with this Key or Once key for good, and returns how
// many it deleted. Email that was already sent stays sent.
func Retract(ctx context.Context, key string) (int, error) {
	return centerOf(ctx).changeByKey(ctx, recipient{}, key, keyChange{})
}

// RetractFor deletes the user's notifications with this key, as Retract does.
func RetractFor(ctx context.Context, user any, key string) (int, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return 0, err
	}

	return c.changeByKey(ctx, to, key, keyChange{})
}

// changeByKey changes the notifications with a key, of one recipient or of every recipient when
// to has no ID, and broadcasts each change once it committed.
func (c *center) changeByKey(ctx context.Context, to recipient, key string, change keyChange) (int, error) {
	if change.update != nil {
		if err := change.update.Validate(); err != nil {
			return 0, err
		}
	}
	owner := ""
	if to.id != "" {
		owner = to.owner()
	}
	rows, err := changeByKey(ctx, owner, key, change)
	if err != nil {
		return 0, err
	}

	return len(rows), c.broadcastCommitted(ctx, rows, to, change.kind())
}

// broadcastCommitted broadcasts committed changes to each row's recipient. A failure for one
// recipient doesn't stop the others, and the first failure is returned.
func (c *center) broadcastCommitted(ctx context.Context, rows []changedItem, to recipient, kind string) error {
	if !c.config.BroadcastChanges {
		return nil
	}
	var first error
	for _, row := range rows {
		err := func() error {
			user := to
			if user.id == "" || user.owner() != row.owner {
				// The user's Route holds the audiences whose announcements their counts include.
				owner, err := recipientFromOwner(row.owner)
				if err != nil {
					return err
				}
				_, loaded, err := c.userOf(ctx, owner)
				if db.IsNotFound(err) {
					return nil
				}
				if err != nil {
					return err
				}
				if user, err = c.recipientOf(loaded); err != nil {
					return err
				}
			}
			s, err := c.scopeOf(ctx, user)
			if err != nil {
				return err
			}
			var change any
			switch kind {
			case "delete":
				change = ordered{{"kind", "delete"}, {"ids", []string{row.item.id}}}
			case "update":
				change = ordered{{"kind", "update"}, {"item", row.item.serialize(s, row.revision)}}
			case "result":
				change = row.item.stateChange(s)
			default:
				// An unsnoozed notification moves to the top of the list, as a new one does.
				change = append(row.item.stateChange(s), field{"item", row.item.serialize(s, nil)})
			}
			counts, err := c.countsForItem(ctx, s, row.item)
			if err != nil {
				return err
			}
			c.broadcast(ctx, user.channel(), "inertiaui.inbox.changed", ordered{{"change", change}, {"counts", counts}})

			return nil
		}()
		first = cmp.Or(first, err)
	}

	return first
}

// Announcement is one message that every user of its audience sees in their notification center,
// such as a maintenance window. Publish stores it once, so users who sign up later see it too:
//
//	id, err := notifications.Announcement{
//		Message:  notifications.Message{Title: "Scheduled maintenance on Sunday"},
//		Audience: "admins",
//	}.Publish(ctx)
type Announcement struct {
	// Message is what the notification center shows. Its Key, Once, Collapse, Mention and waiting
	// channels only apply to personal notifications, and its actions can't have a Result.
	Message Message
	// Audience is the audience a user's Route must list to see the announcement. Empty reaches
	// every user.
	Audience string
	// ExpiresAt hides the announcement from this time on. Zero keeps it.
	ExpiresAt time.Time
}

// Publish stores the announcement and returns its ID. With BroadcastAnnouncements on, open pages
// fetch it right away.
func (a Announcement) Publish(ctx context.Context) (string, error) {
	c := centerOf(ctx)
	m := a.Message
	if err := m.Validate(); err != nil {
		return "", err
	}
	for _, action := range m.Actions {
		if action.result != nil {
			return "", errors.New("notifications: announcement actions cannot have a result")
		}
	}
	if m.Key != "" || m.Once != "" || m.Collapse > 0 || m.Mention || m.Push || m.UnlessReadWithin > 0 || len(m.WaitingChannels) > 0 {
		return "", errors.New("notifications: announcements cannot use Key, Once, Collapse, Mention, Push or UnlessReadWithin")
	}
	message, err := marshal(m)
	if err != nil {
		return "", err
	}
	stored, err := marshal(history{})
	if err != nil {
		return "", err
	}
	var expires any
	if !a.ExpiresAt.IsZero() {
		expires = a.ExpiresAt.Unix()
	}
	id := str.UUID()
	err = db.Table("iun_items").Insert(tables(ctx), db.Values{
		"id": id, "kind": cmp.Or(m.Type, "announcement"), "category": stringOrNil(m.Category),
		"context": stringOrNil(m.Context), "message": string(message), "history": string(stored),
		"created": now(ctx), "audience": stringOrNil(a.Audience), "expires": expires,
	})
	if err != nil {
		return "", err
	}
	if c.config.BroadcastAnnouncements {
		c.broadcast(ctx, AnnouncementsChannel, "inertiaui.announcement.published",
			ordered{{"id", id}, {"context", stringOrNil(m.Context)}})
	}

	return id, nil
}
