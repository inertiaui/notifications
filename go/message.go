package notifications

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
	"slices"
	"strconv"
	"time"
)

// Message is a notification in the recipient's notification center, which the inbox channel
// stores. Return it from a notification's Messages method, in the Channels of
// notification.Messages:
//
//	func (n InvoicePaid) Messages(ctx context.Context, user *models.User) (notification.Messages, error) {
//		return notification.Messages{
//			Channels: []any{notifications.Message{
//				Title:    "Invoice :number paid",
//				Replace:  map[string]any{"number": n.Invoice.Number},
//				Body:     "Paid by card.",
//				URL:      n.URL,
//				Category: "billing",
//			}},
//		}, nil
//	}
//
// The title, body and action texts may be translation keys with :name placeholders, which the
// notification center translates and replaces when the recipient reads them.
type Message struct {
	// ID identifies the delivery, so a retried send never stores the notification twice. Leave it
	// empty to let the inbox channel choose a UUID for each send, which a queued notification
	// keeps across retries. Set it to a UUID, such as from str.UUID(), to recognize one event
	// across separate sends, or to check the delivery later with Decide. The notification center
	// shows a notification under the ID of its first delivery, so it must be a UUID.
	ID string
	// Type is the notification type, such as "invoice-paid", which the frontend receives as the
	// item's type.
	Type string
	// Title is the title, or its translation key, with optional :name placeholders.
	Title string
	// Replace holds the values of the title's placeholders.
	Replace map[string]any
	// Body is the text below the title, or its translation key.
	Body string
	// BodyReplace holds the values of the body's placeholders.
	BodyReplace map[string]any
	// Icon is the name of an icon from the component's icons prop or an icon resolver.
	Icon string
	// Image is the URL of an image shown below the body.
	Image string
	// URL is visited with Inertia when the user opens the notification, which marks it as read.
	URL string
	// Actions are the action buttons, in the order they show.
	Actions []*Action
	// Actor is who caused the notification, such as a user or an external service.
	Actor *Actor
	// Category is the preference category, used by the category filter, custom tabs, the
	// throttle and the recipient's channel preferences.
	Category string
	// Group is the thread key of related notifications, used for grouping, collapsing and muting.
	Group string
	// Context is the team or tenant that the notification belongs to.
	Context string
	// Toast is the toast type to show the notification as, such as ToastSuccess, or empty for no
	// toast.
	Toast ToastType
	// Data is extra frontend data, available as item.data.
	Data map[string]any
	// Key replaces the recipient's stored notification with the same key, instead of adding one.
	Key string
	// Once stores and sends the notification only once per recipient under this key.
	Once string
	// Collapse is how long later notifications with the same Group collapse into this one, in
	// whole seconds. It needs a Group, and can't be combined with Key or Once.
	Collapse time.Duration
	// Mention marks the notification as mentioning the recipient directly, so it reaches a muted
	// thread.
	Mention bool
	// Push sends the notification to the recipient's devices with Web Push too, while
	// Config.Push is enabled. List "push" in WaitingChannels to push only when it's still unread.
	Push bool
	// UnlessReadWithin is how long the WaitingChannels wait for the notification to be read, in
	// whole seconds.
	UnlessReadWithin time.Duration
	// WaitingChannels are the channels, such as "mail", that send only when the notification is
	// still unread after UnlessReadWithin. Decide applies the wait.
	WaitingChannels []string
}

// Actor is who caused a notification, such as a user or an external service.
type Actor struct {
	// Key identifies the actor, such as a user's ID. Collapsed notifications count distinct actors
	// by their key, or by their name without one. The browser never receives it.
	Key string `json:"key,omitzero"`
	// Name is the name shown in the notification and in :actors.
	Name string `json:"name,omitzero"`
	// Avatar is the URL of the actor's avatar image.
	Avatar string `json:"avatar,omitzero"`
}

func (a Actor) identity() string {
	switch {
	case a.Key != "":
		return "id:" + a.Key
	case a.Name != "":
		return "name:" + a.Name
	default:
		return ""
	}
}

func (a Actor) wire() map[string]any {
	actor := map[string]any{}
	if a.Name != "" {
		actor["name"] = a.Name
	}
	if a.Avatar != "" {
		actor["avatar"] = a.Avatar
	}

	return actor
}

// Validate reports the first invalid combination in the message, such as Collapse without a Group,
// or an action without a URL or an event. Laravel calls it when it builds the notification.
func (m Message) Validate() error {
	if m.ID != "" && !isUUID(m.ID) {
		return fmt.Errorf("notifications: the message's ID must be a UUID, such as from str.UUID(), not %q", m.ID)
	}
	if m.Collapse < 0 || m.UnlessReadWithin < 0 {
		return errors.New("notifications: Collapse and UnlessReadWithin can't be negative")
	}
	// Queued jobs and the database keep both in whole seconds.
	if m.Collapse%time.Second != 0 || m.UnlessReadWithin%time.Second != 0 {
		return errors.New("notifications: Collapse and UnlessReadWithin must be whole seconds")
	}
	if m.Collapse > 0 && (m.Group == "" || m.Key != "" || m.Once != "") {
		return errors.New("notifications: collapse requires a group and cannot be combined with key or once")
	}
	if slices.Contains(m.WaitingChannels, "inbox") {
		return errors.New("notifications: the inbox channel cannot wait for itself to be read")
	}
	if (m.UnlessReadWithin > 0) != (len(m.WaitingChannels) > 0) {
		return errors.New("notifications: UnlessReadWithin and WaitingChannels go together")
	}
	if m.Toast != "" {
		if err := m.Toast.validate(); err != nil {
			return err
		}
	}
	for _, action := range m.Actions {
		if action == nil {
			return errors.New("notifications: the message has a nil action")
		}
		if err := action.validate(); err != nil {
			return err
		}
	}

	return nil
}

// readDelay returns how long channel waits for a read, and whether it waits.
func (m Message) readDelay(channel string) (time.Duration, bool) {
	if m.UnlessReadWithin > 0 && slices.Contains(m.WaitingChannels, channel) {
		return m.UnlessReadWithin, true
	}

	return 0, false
}

// storedMessage is a message as queued jobs and the iun_items table keep it. Durations are
// seconds, since encoding/json/v2 has no representation for time.Duration.
type storedMessage struct {
	ID               string           `json:"id,omitzero"`
	Type             string           `json:"type,omitzero"`
	Title            string           `json:"title"`
	Replace          map[string]any   `json:"title_replace,omitzero"`
	Body             string           `json:"body,omitzero"`
	BodyReplace      map[string]any   `json:"body_replace,omitzero"`
	Icon             string           `json:"icon,omitzero"`
	Image            string           `json:"image,omitzero"`
	URL              string           `json:"url,omitzero"`
	Actions          []map[string]any `json:"actions,omitzero"`
	Actor            *Actor           `json:"actor,omitzero"`
	Category         string           `json:"category,omitzero"`
	Group            string           `json:"group,omitzero"`
	Context          string           `json:"context,omitzero"`
	Toast            ToastType        `json:"toast,omitzero"`
	Data             map[string]any   `json:"meta,omitzero"`
	Key              string           `json:"key,omitzero"`
	Once             string           `json:"once,omitzero"`
	Collapse         int64            `json:"collapse_seconds,omitzero"`
	Mention          bool             `json:"mention,omitzero"`
	Push             bool             `json:"push,omitzero"`
	UnlessReadWithin int64            `json:"read_within_seconds,omitzero"`
	WaitingChannels  []string         `json:"waiting_channels,omitzero"`
}

// MarshalJSON encodes the message for a queued job, with each action's untranslated texts and
// replacements.
func (m Message) MarshalJSON() ([]byte, error) {
	stored := storedMessage{
		ID: m.ID, Type: m.Type, Title: m.Title, Replace: m.Replace, Body: m.Body,
		BodyReplace: m.BodyReplace, Icon: m.Icon, Image: m.Image, URL: m.URL, Actor: m.Actor,
		Category: m.Category, Group: m.Group, Context: m.Context, Toast: m.Toast, Data: m.Data,
		Key: m.Key, Once: m.Once, Collapse: int64(m.Collapse / time.Second), Mention: m.Mention, Push: m.Push,
		UnlessReadWithin: int64(m.UnlessReadWithin / time.Second), WaitingChannels: m.WaitingChannels,
	}
	for _, action := range m.Actions {
		if action == nil {
			return nil, errors.New("notifications: the message has a nil action")
		}
		stored.Actions = append(stored.Actions, action.inbox())
	}

	return json.Marshal(stored)
}

// exactIntegers decodes a JSON integer into an int64, or a uint64 above its range, instead of a
// float64, so a placeholder value such as a large ID keeps every digit.
var exactIntegers = json.WithUnmarshalers(json.UnmarshalFromFunc(func(dec *jsontext.Decoder, v *any) error {
	if dec.PeekKind() != '0' {
		return errors.ErrUnsupported
	}
	value, err := dec.ReadValue()
	if err != nil {
		return err
	}
	if n, err := strconv.ParseInt(string(value), 10, 64); err == nil {
		*v = n
	} else if n, err := strconv.ParseUint(string(value), 10, 64); err == nil {
		*v = n
	} else {
		*v, err = strconv.ParseFloat(string(value), 64)

		return err
	}

	return nil
}))

// UnmarshalJSON decodes a message that MarshalJSON encoded.
func (m *Message) UnmarshalJSON(data []byte) error {
	var stored storedMessage
	if err := json.Unmarshal(data, &stored, exactIntegers); err != nil {
		return err
	}
	*m = Message{
		ID: stored.ID, Type: stored.Type, Title: stored.Title, Replace: stored.Replace,
		Body: stored.Body, BodyReplace: stored.BodyReplace, Icon: stored.Icon, Image: stored.Image,
		URL: stored.URL, Actor: stored.Actor, Category: stored.Category, Group: stored.Group,
		Context: stored.Context, Toast: stored.Toast, Data: stored.Data, Key: stored.Key,
		Once: stored.Once, Collapse: time.Duration(stored.Collapse) * time.Second,
		Mention: stored.Mention, Push: stored.Push, UnlessReadWithin: time.Duration(stored.UnlessReadWithin) * time.Second,
		WaitingChannels: stored.WaitingChannels,
	}
	for _, action := range stored.Actions {
		decoded, err := actionFromInbox(action)
		if err != nil {
			return fmt.Errorf("notifications: decoding an action: %w", err)
		}
		m.Actions = append(m.Actions, decoded)
	}

	return nil
}

// content is the stored message's actions as JSON objects, which items read without decoding
// them into actions.
func (m Message) actions() []map[string]any {
	actions := make([]map[string]any, 0, len(m.Actions))
	for _, action := range m.Actions {
		actions = append(actions, action.inbox())
	}

	return actions
}

// withContent replaces what readers see, and keeps the delivery rules, category, group and
// context of m.
func (m Message) withContent(content Message) Message {
	m.Title, m.Replace = content.Title, content.Replace
	m.Body, m.BodyReplace = content.Body, content.BodyReplace
	m.Icon, m.Image, m.URL = content.Icon, content.Image, content.URL
	m.Actions, m.Actor, m.Toast, m.Data = content.Actions, content.Actor, content.Toast, content.Data

	return m
}
