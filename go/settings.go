package notifications

import (
	"context"
	"encoding/json/v2"
	"errors"
	"time"

	"go.laravel.com/date"
)

// UserPreferences are a user's notification preferences, as [PreferencesOf] reads them. Users
// change them on their settings page, and the application with [UpdatePreferences].
type UserPreferences struct {
	stored storedPreferences
	config Preferences
	at     time.Time
}

// PreferencesOf reads a user's notification preferences. A user who saved nothing gets the
// defaults of the configured Preferences:
//
//	prefs, err := notifications.PreferencesOf(r, &user)
//	if err != nil {
//		return web.Fail(err)
//	}
//
//	if prefs.Allows("billing", "mail") {
//		// Send the invoice by email...
//	}
func PreferencesOf(ctx context.Context, user any) (UserPreferences, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return UserPreferences{}, err
	}
	stored, err := c.preferencesOf(ctx, to.owner())

	return c.userPreferences(ctx, stored), err
}

func (c *center) userPreferences(ctx context.Context, stored storedPreferences) UserPreferences {
	return UserPreferences{stored: stored, config: c.config.Preferences, at: date.Now(ctx)}
}

// Allows reports whether the user receives the category on the preference channel, such as
// "mail". It's false when the user turned the channel off for the category or for every category,
// and for an opt-in category until they turn it on. Unlisted and locked categories are always
// allowed.
func (p UserPreferences) Allows(category, channel string) bool {
	listed, ok := p.config.category(category)
	if !ok {
		return true
	}

	return listed.Locked || !p.config.hasChannel(listed, channel) ||
		p.stored.channelEnabled(p.config, channel) && p.stored.choice(p.config, category, channel)
}

// ChannelEnabled reports whether the user left the preference channel on for every category.
func (p UserPreferences) ChannelEnabled(channel string) bool {
	return p.stored.channelEnabled(p.config, channel)
}

// Frequency returns how often the user receives the category on the digest channels.
func (p UserPreferences) Frequency(category string) Frequency {
	return p.stored.frequency(p.config, category)
}

// Timezone returns the timezone of the user's digests and notification hours.
func (p UserPreferences) Timezone() *time.Location {
	return p.stored.timezone(p.config)
}

// NotificationHours returns the user's notification hours. Enabled reports whether the user
// turned them on, and Days holds the ranges of every weekday.
func (p UserPreferences) NotificationHours() NotificationHours {
	return NotificationHours(p.stored.notificationHours(p.config))
}

// WithinNotificationHours reports whether notifications reach the user at this time, which is
// always true without notification hours.
func (p UserPreferences) WithinNotificationHours(at time.Time) bool {
	return p.stored.withinNotificationHours(p.config, at)
}

// PausedUntil returns the end of the user's pause, or nil when they didn't pause their
// notifications.
func (p UserPreferences) PausedUntil() *time.Time {
	return p.stored.pausedUntil(p.config, p.at)
}

// PreferenceChange is a change to a user's notification preferences, which [UpdatePreferences]
// saves. Fields that are empty stay as they are.
type PreferenceChange struct {
	// Categories turns preference channels on and off for categories, by category key and then
	// channel key. Hidden and locked categories and channels a category doesn't offer are left out.
	Categories map[string]map[string]bool
	// Channels turns preference channels on and off for every category, by channel key.
	Channels map[string]bool
	// Frequencies sets the digest frequencies, by category key. Hidden categories stay as they are.
	Frequencies map[string]Frequency
	// Timezone is the name of the user's timezone, such as "Europe/Amsterdam".
	Timezone string
	// NotificationHours turns the notification hours on or off, and sets the ranges of the days
	// it lists.
	NotificationHours *HoursChange
}

// HoursChange is a change to a user's notification hours.
type HoursChange struct {
	// Enabled turns the notification hours on or off, or leaves them as they are when it's nil.
	Enabled *bool
	// Days sets the ranges of these lowercase weekdays, such as "09:00-17:00". An empty slice
	// turns a day off.
	Days map[string][]string
}

// UpdatePreferences saves a change to a user's notification preferences and returns them, as
// the settings page does. It returns an error for an unknown timezone, frequency, weekday or range,
// and dispatches [PreferencesChanged] when something changed:
//
//	prefs, err := notifications.UpdatePreferences(r, &user, notifications.PreferenceChange{
//		Categories: map[string]map[string]bool{"billing": {"mail": false}},
//	})
func UpdatePreferences(ctx context.Context, user any, change PreferenceChange) (UserPreferences, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil {
		return UserPreferences{}, err
	}
	update := preferenceUpdate{Preferences: change.Categories, Channels: change.Channels}
	for key, frequency := range change.Frequencies {
		update.Frequencies = setIn(update.Frequencies, key, string(frequency))
	}
	if change.Timezone != "" {
		update.Timezone = &change.Timezone
	}
	if hours := change.NotificationHours; hours != nil {
		update.NotificationHours = &struct {
			Enabled *bool               `json:"enabled"`
			Days    map[string][]string `json:"days"`
		}{hours.Enabled, hours.Days}
	}
	stored, err := c.savePreferences(ctx, to, user, func(s *storedPreferences) error {
		return s.apply(c.config.Preferences.forRecipient(to), update)
	})

	return c.userPreferences(ctx, stored), err
}

// Pause pauses a user's notifications until a time, as the pause menu does. Notifications of
// unlocked categories arrive quietly until then. It needs Preferences.Pause.Enabled, and
// dispatches [Paused].
func Pause(ctx context.Context, user any, until time.Time) error {
	return centerOf(ctx).pause(ctx, user, &until)
}

// Resume ends a user's pause, and dispatches [Resumed] when they were paused.
func Resume(ctx context.Context, user any) error {
	return centerOf(ctx).pause(ctx, user, nil)
}

var errPauseDisabled = errors.New("notifications: pausing needs Preferences.Pause.Enabled")

func (c *center) pause(ctx context.Context, user any, until *time.Time) error {
	if !c.config.Preferences.Pause.Enabled {
		return errPauseDisabled
	}
	if until != nil && !until.After(date.Now(ctx)) {
		return invalidField("until", "The pause must end in the future.")
	}
	to, err := c.recipientOf(user)
	if err != nil {
		return err
	}
	stored, err := c.savePreferences(ctx, to, user, func(s *storedPreferences) error {
		s.PausedUntil = until

		return nil
	})
	if err != nil {
		return err
	}
	s, err := c.scopeOf(ctx, to)
	if err != nil {
		return err
	}
	_, err = c.changed(ctx, to, s, c.pauseChange(ctx, stored))

	return err
}

// pauseChange returns the change that tells the recipient's panels about their pause.
func (c *center) pauseChange(ctx context.Context, stored storedPreferences) ordered {
	var paused any
	if end := stored.pausedUntil(c.config.Preferences, date.Now(ctx)); end != nil {
		paused = iso(*end)
	}

	return ordered{{"kind", "pause"}, {"until", paused}}
}

// PreferencesChanged tells the application that a user changed their notification preferences,
// on the settings page or with [UpdatePreferences]. Each field holds only what changed. Listen for
// it with the user model's type:
//
//	func SyncNewsletter(ctx context.Context, e notifications.PreferencesChanged[models.User]) error {
//		subscribed, changed := e.Categories["product"]["mail"]
//		if !changed {
//			return nil
//		}
//
//		return newsletter.Update(ctx, e.User.Email, subscribed)
//	}
type PreferencesChanged[U any] struct {
	// User is the user whose preferences changed.
	User *U
	// Categories are the new switches that changed, by category key and then channel key.
	Categories map[string]map[string]bool
	// Channels are the new switches for every category that changed, by channel key.
	Channels map[string]bool
	// Frequencies are the new digest frequencies that changed, by category key.
	Frequencies map[string]Frequency
	// NotificationHours are the new notification hours, or nil when they didn't change.
	NotificationHours *NotificationHours
}

// Paused tells the application that a user paused their notifications, or changed the end of
// their pause, from the pause menu or with [Pause].
type Paused[U any] struct {
	// User is the user who paused their notifications.
	User *U
	// Until is the end of the pause.
	Until time.Time
}

// Resumed tells the application that a user ended their pause early, from the panel or with
// [Resume].
type Resumed[U any] struct {
	// User is the user who resumed their notifications.
	User *U
}

// preferenceEvent is what changed in a recipient's preferences, which the package's dispatch
// function turns into a PreferencesChanged, Paused or Resumed event of the user type.
type preferenceEvent struct {
	kind        string
	until       time.Time
	categories  map[string]map[string]bool
	channels    map[string]bool
	frequencies map[string]Frequency
	hours       *NotificationHours
}

// savePreferences changes a recipient's preferences, and dispatches the event of the change once
// it's saved. user is the user to name in the event, or nil for the signed-in user.
func (c *center) savePreferences(ctx context.Context, to recipient, user any, change func(s *storedPreferences) error) (storedPreferences, error) {
	var before storedPreferences
	after, err := c.changePreferences(ctx, to.owner(), func(s *storedPreferences) error {
		// The change edits the maps in place, so the earlier preferences are a deep copy.
		encoded, err := marshal(*s)
		if err != nil {
			return err
		}
		before = storedPreferences{}
		if err := json.Unmarshal(encoded, &before); err != nil {
			return err
		}

		return change(s)
	})
	if err != nil {
		return after, err
	}
	if e := preferenceEventOf(c.config.Preferences, before, after, date.Now(ctx)); e != nil && c.dispatch != nil {
		return after, c.dispatch(ctx, user, *e)
	}

	return after, nil
}

// preferenceEventOf returns what changed between two versions of a recipient's preferences, or
// nil when nothing did.
func preferenceEventOf(cfg Preferences, before, after storedPreferences, at time.Time) *preferenceEvent {
	if !equalTimes(before.PausedUntil, after.PausedUntil) {
		if after.PausedUntil != nil {
			return &preferenceEvent{kind: "paused", until: *after.PausedUntil}
		}
		if before.PausedUntil != nil && before.PausedUntil.After(at) {
			return &preferenceEvent{kind: "resumed"}
		}
	}
	e := &preferenceEvent{kind: "changed"}
	for _, key := range sortedKeys(after.Switches) {
		if before.channelEnabled(cfg, key) != after.channelEnabled(cfg, key) {
			e.channels = setIn(e.channels, key, after.Switches[key])
		}
	}
	for _, category := range sortedKeys(after.Choices) {
		for _, channel := range sortedKeys(after.Choices[category]) {
			if before.choice(cfg, category, channel) != after.choice(cfg, category, channel) {
				e.categories = setIn(e.categories, category, setIn(e.categories[category], channel, after.Choices[category][channel]))
			}
		}
	}
	for _, key := range sortedKeys(after.Frequencies) {
		if before.frequency(cfg, key) != after.frequency(cfg, key) {
			e.frequencies = setIn(e.frequencies, key, after.frequency(cfg, key))
		}
	}
	beforeHours, _ := marshal(before.Hours)
	afterHours, _ := marshal(after.Hours)
	if string(beforeHours) != string(afterHours) {
		h := NotificationHours(after.notificationHours(cfg))
		e.hours = &h
	}
	if e.hours == nil && len(e.channels) == 0 && len(e.categories) == 0 && len(e.frequencies) == 0 {
		return nil
	}

	return e
}

// equalTimes reports whether two optional times are both nil or the same instant.
func equalTimes(a, b *time.Time) bool {
	return a == nil && b == nil || a != nil && b != nil && a.Equal(*b)
}
