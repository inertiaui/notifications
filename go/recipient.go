package notifications

import (
	"context"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json/v2"
	"errors"
	"slices"
	"strings"

	"go.laravel.com/date"
	"go.laravel.com/str"
)

// Route scopes a user's notification center. A user model returns it from an InboxRoute method:
//
//	func (u User) InboxRoute() notifications.Route {
//		return notifications.Route{
//			Context:   strconv.FormatInt(u.CurrentTeamID, 10),
//			Audiences: []string{u.Plan},
//		}
//	}
type Route struct {
	// Context is the team or tenant whose notifications the user sees. Lists and counts leave out
	// the notifications and announcements of other contexts. Empty shows every personal
	// notification, and the announcements without a context.
	Context string
	// Audiences are the announcement audiences the user belongs to.
	Audiences []string
	// PreferenceCategories are the configured categories the user may see and change on their
	// settings page. Nil offers every category; an empty, non-nil slice offers none. This doesn't
	// change delivery or the user's saved choices for hidden categories.
	PreferenceCategories []string
}

// recipient is who receives notifications: a user, with the settings of its Route.
type recipient struct {
	kind, id             string
	context              string
	audiences            []string
	preferenceCategories []string
}

// owner returns the key of the recipient's notifications, the JSON array ["kind","id"].
func (r recipient) owner() string {
	encoded, _ := json.Marshal([]string{r.kind, r.id})

	return string(encoded)
}

// channel returns the recipient's private broadcast channel, such as user.1.
func (r recipient) channel() string {
	return r.kind + "." + r.id
}

// identity returns the value of the shared prop's user field: a hash of the kind, the ID and the
// context, which lets the frontend tell recipients apart without learning their IDs.
func (r recipient) identity() string {
	var context any
	if r.context != "" {
		context = r.context
	}
	encoded, _ := json.Marshal([]any{r.kind, r.id, context})
	sum := sha256.Sum256(encoded)

	return base64.RawURLEncoding.EncodeToString(sum[:])
}

// recipientFromOwner decodes the key that owner returns, without a context or audiences.
func recipientFromOwner(owner string) (recipient, error) {
	var pair []string
	if err := json.Unmarshal([]byte(owner), &pair); err != nil || len(pair) != 2 {
		return recipient{}, errors.New("notifications: the owner key isn't a [kind, id] pair")
	}

	return recipient{kind: pair[0], id: pair[1]}, nil
}

// deliveryRoute is the recipient of an inbox notification, which a queued one keeps in its job.
// Laravel Go builds it once per send, so Delivery identifies one send of the notification to the
// recipient, and the job's retries keep it. A route must be comparable, so Audiences holds the
// recipient's audiences as a JSON array.
type deliveryRoute struct {
	Kind      string `json:"kind"`
	ID        string `json:"id"`
	Context   string `json:"context,omitzero"`
	Audiences string `json:"audiences,omitzero"`
	Delivery  string `json:"delivery,omitzero"`
}

// routeTo returns the delivery route of a new send to the recipient.
func routeTo(to recipient) deliveryRoute {
	route := deliveryRoute{Kind: to.kind, ID: to.id, Context: to.context, Delivery: str.UUID()}
	if len(to.audiences) > 0 {
		encoded, _ := json.Marshal(to.audiences)
		route.Audiences = string(encoded)
	}

	return route
}

func (d deliveryRoute) recipient() recipient {
	to := recipient{kind: d.Kind, id: d.ID, context: d.Context}
	if d.Audiences != "" {
		_ = json.Unmarshal([]byte(d.Audiences), &to.audiences)
	}

	return to
}

// scope is what a recipient may see of the notification center, and how it reads it.
type scope struct {
	owner     string
	context   string
	audiences []string
	// disabled are the preference categories whose inbox channel the recipient turned off. Their
	// announcements are hidden.
	disabled []string
	// quietCategories are the categories that a pause or notification hours silence. Their
	// announcements show as quiet.
	quietCategories []string
	// quiet silences uncategorized announcements too.
	quiet bool
	// muteEnabled reports whether users may mute threads. Without it, no item reports muted.
	muteEnabled bool
	// translate translates a text or translation key for the recipient.
	translate func(key string) string
}

// text translates key and replaces its placeholders.
func (s scope) text(key string, replace map[string]any) string {
	if s.translate != nil {
		key = s.translate(key)
	}

	return replacePlaceholders(key, replace)
}

// scopeOf returns the scope of a recipient in ctx, with its preferences.
func (c *center) scopeOf(ctx context.Context, to recipient) (scope, error) {
	prefs, err := c.preferencesOf(ctx, to.owner())
	if err != nil {
		return scope{}, err
	}

	return c.scopeWith(ctx, to, prefs), nil
}

// scopeWith returns the scope of a recipient with the preferences already read.
func (c *center) scopeWith(ctx context.Context, to recipient, prefs storedPreferences) scope {
	s := scope{
		owner:       to.owner(),
		context:     to.context,
		audiences:   slices.Clone(to.audiences),
		muteEnabled: c.config.offers("mute"),
		translate:   func(key string) string { return c.translateText(ctx, key) },
	}
	now := date.Now(ctx)
	for _, category := range c.config.Preferences.Categories {
		if !prefs.allows(c.config.Preferences, category.Key, "inbox") {
			s.disabled = append(s.disabled, category.Key)
		}
		if prefs.silences(c.config.Preferences, category.Key, now) {
			s.quietCategories = append(s.quietCategories, category.Key)
		}
	}

	return s
}

// plainScope returns the scope of an owner without a context, preferences or translation, for
// work that spans recipients.
func plainScope(owner string) scope {
	return scope{owner: owner, muteEnabled: true}
}

// translateText translates a text with the application's Translate function.
func (c *center) translateText(ctx context.Context, key string) string {
	if c.config.Translate == nil || strings.TrimSpace(key) == "" {
		return key
	}

	return c.config.Translate(ctx, key)
}
