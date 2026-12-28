package notifications

import (
	"cmp"
	"context"
	"encoding/json/v2"
	"fmt"
	"slices"
	"strconv"
	"strings"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/db"
)

// weekdays are the keys of notification hours, from Monday.
var weekdays = [7]string{"monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"}

// Frequency is how often a recipient receives a category on the channels that digests hold.
type Frequency string

// The digest frequencies.
const (
	// Instant sends each notification right away. It's always offered, and the default.
	Instant Frequency = "instant"
	// Hourly sends a digest at the start of each hour in the recipient's timezone.
	Hourly Frequency = "hourly"
	// Daily sends a digest each day at Preferences.DigestTime in the recipient's timezone.
	Daily Frequency = "daily"
	// Weekly sends a digest each week on Preferences.DigestWeekday at Preferences.DigestTime.
	Weekly Frequency = "weekly"
)

// Preferences are the categories and channels that users turn on and off on their settings page,
// with the digest frequencies, notification hours and pausing they may choose.
type Preferences struct {
	// Channels are the columns of switches, in the order they show. Defaults to "inbox" and
	// "mail".
	Channels []PreferenceChannel
	// Groups are the headings that collect related categories, in the order they show.
	Groups []Group
	// Categories are the rows of switches, in the order they show. A notification without a
	// listed category is always sent.
	Categories []Category
	// DigestChannels are the preference channels that digests, notification hours and pauses
	// hold. Defaults to "mail".
	DigestChannels []string
	// Frequencies are the digest frequencies users may choose besides Instant. Defaults to
	// Hourly, Daily and Weekly.
	Frequencies []Frequency
	// DigestTime is the time of day, in each recipient's timezone, when daily and weekly digests
	// go out, such as "08:00". Defaults to "08:00".
	DigestTime string
	// DigestWeekday is the day when weekly digests go out. Defaults to time.Monday.
	DigestWeekday time.Weekday
	// Timezone is the timezone of users who haven't saved one. Defaults to UTC.
	Timezone *time.Location
	// NotificationHours lets users choose the hours of each day when notifications reach them.
	NotificationHours NotificationHours
	// Pause lets users pause their notifications for a while.
	Pause PauseMenu
}

// PreferenceChannel is a column of switches on the settings page.
type PreferenceChannel struct {
	// Key identifies the channel in the saved preferences, such as "mail".
	Key string
	// Label is the column's heading, or its translation key.
	Label string
	// Via are the notification channels the switch controls, such as "inbox" and "broadcast".
	Via []string
	// NoGlobalSwitch hides the switch that turns the channel off for every category at once.
	NoGlobalSwitch bool
}

// Category is a row of switches on the settings page.
type Category struct {
	// Key is the category key, as in Message.Category.
	Key string
	// Label is the row's label, or its translation key. Empty shows the key.
	Label string
	// Description is the text below the label, or its translation key.
	Description string
	// Group is the key of the group the category shows in.
	Group string
	// Locked always sends the category, such as security alerts. Its switches show as on and
	// can't be changed.
	Locked bool
	// OptIn keeps the category off until the user turns it on.
	OptIn bool
	// Digest lets users receive the category in an hourly, daily or weekly digest.
	Digest bool
	// Channels are the preference channels the category offers. Nil offers every channel, and an
	// empty slice offers none.
	Channels []string
}

// Group is a heading that collects related categories on the settings page.
type Group struct {
	// Key identifies the group, as in Category.Group.
	Key string
	// Label is the heading, or its translation key. Empty shows the key.
	Label string
	// Description is the text below the heading, or its translation key.
	Description string
}

// NotificationHours lets users choose the hours of each day when notifications reach them, in
// their own timezone. Outside those hours, notifications arrive quietly.
type NotificationHours struct {
	// Enabled lets users choose notification hours.
	Enabled bool
	// Days are the initial hours by lowercase weekday, as ranges such as "09:00-17:00". A day
	// that isn't listed defaults to "07:00-22:00".
	Days map[string][]string
}

// PauseMenu lets users pause their notifications from the notification center's panel.
type PauseMenu struct {
	// Enabled lets users pause their notifications.
	Enabled bool
	// Presets are the entries of the pause menu, as minutes or "tomorrow". Defaults to 30, 60,
	// 120 and "tomorrow".
	Presets []any
}

// DefaultPreferences returns the preference defaults, which match Laravel PHP's.
func DefaultPreferences() Preferences {
	return Preferences{
		Channels: []PreferenceChannel{
			{Key: "inbox", Label: "In the app", Via: []string{"inbox", "database", "broadcast"}},
			{Key: "mail", Label: "Email", Via: []string{"mail"}},
		},
		DigestChannels: []string{"mail"},
		Frequencies:    []Frequency{Hourly, Daily, Weekly},
		DigestTime:     "08:00",
		DigestWeekday:  time.Monday,
		Timezone:       time.UTC,
		Pause:          PauseMenu{Presets: []any{30, 60, 120, "tomorrow"}},
	}
}

func (p Preferences) validate() error {
	for day, ranges := range p.NotificationHours.Days {
		if !slices.Contains(weekdays[:], day) {
			return fmt.Errorf("notifications: the notification hours day %q isn't a lowercase weekday", day)
		}
		for _, r := range ranges {
			if _, _, ok := timeRange(r); !ok {
				return fmt.Errorf("notifications: the notification hours %q of %s aren't a range such as 09:00-17:00", r, day)
			}
		}
	}
	for _, frequency := range p.Frequencies {
		if !slices.Contains([]Frequency{Hourly, Daily, Weekly}, frequency) {
			return fmt.Errorf("notifications: the frequency %q isn't hourly, daily or weekly", frequency)
		}
	}
	if _, ok := clock(cmp.Or(p.DigestTime, "08:00")); !ok {
		return fmt.Errorf("notifications: the DigestTime %q isn't a time of day such as 08:00", p.DigestTime)
	}
	if p.DigestWeekday < time.Sunday || p.DigestWeekday > time.Saturday {
		return fmt.Errorf("notifications: the DigestWeekday %d isn't a day of the week", p.DigestWeekday)
	}
	for _, category := range p.Categories {
		if category.Key == "" || category.Key == "*" {
			return fmt.Errorf("notifications: the category key %q is reserved", category.Key)
		}
	}

	return nil
}

func (p Preferences) channel(key string) (PreferenceChannel, bool) {
	i := slices.IndexFunc(p.Channels, func(c PreferenceChannel) bool { return c.Key == key })
	if i < 0 || key == "*" {
		return PreferenceChannel{}, false
	}

	return p.Channels[i], true
}

// forRecipient limits the preference controls, without changing the delivery configuration.
func (p Preferences) forRecipient(to recipient) Preferences {
	if to.preferenceCategories == nil {
		return p
	}
	categories := make([]Category, 0, len(p.Categories))
	for _, category := range p.Categories {
		if slices.Contains(to.preferenceCategories, category.Key) {
			categories = append(categories, category)
		}
	}
	p.Categories = categories

	return p
}

// category returns the configured category with this key.
func (p Preferences) category(key string) (Category, bool) {
	i := slices.IndexFunc(p.Categories, func(c Category) bool { return c.Key == key })
	if i < 0 || key == "" || key == "*" {
		return Category{}, false
	}

	return p.Categories[i], true
}

// channelFor returns the preference channel that controls the notification channel via.
func (p Preferences) channelFor(via string) (string, bool) {
	for _, channel := range p.Channels {
		if channel.Key != "*" && slices.Contains(channel.Via, via) {
			return channel.Key, true
		}
	}

	return "", false
}

// hasChannel reports whether the category offers the preference channel.
func (p Preferences) hasChannel(category Category, channel string) bool {
	_, ok := p.channel(channel)

	return ok && (category.Channels == nil || slices.Contains(category.Channels, channel))
}

func (p Preferences) offersDigest(category Category) bool {
	return category.Digest && !category.Locked && slices.ContainsFunc(p.DigestChannels, func(channel string) bool {
		return p.hasChannel(category, channel)
	})
}

func (p Preferences) offeredFrequencies() []Frequency {
	offered := []Frequency{Instant}
	for _, frequency := range []Frequency{Hourly, Daily, Weekly} {
		if slices.Contains(p.Frequencies, frequency) {
			offered = append(offered, frequency)
		}
	}

	return offered
}

// pausePresets returns the pause menu entries as positive minutes and "tomorrow", without
// duplicates. Numeric strings such as "90" become numbers.
func (p Preferences) pausePresets() []any {
	presets := []any{}
	for _, entry := range p.Pause.Presets {
		var preset any
		switch entry := entry.(type) {
		case string:
			if entry == "tomorrow" {
				preset = entry
			} else if minutes, err := strconv.Atoi(entry); err == nil && minutes > 0 {
				preset = minutes
			}
		case int:
			if entry > 0 {
				preset = entry
			}
		case float64:
			if entry > 0 && entry == float64(int(entry)) {
				preset = int(entry)
			}
		}
		if preset != nil && !slices.Contains(presets, preset) {
			presets = append(presets, preset)
		}
	}

	return presets
}

// clock parses a time of day such as "09:30" into minutes after midnight.
func clock(text string) (int, bool) {
	if len(text) != 5 || text[2] != ':' {
		return 0, false
	}
	for _, i := range []int{0, 1, 3, 4} {
		if text[i] < '0' || text[i] > '9' {
			return 0, false
		}
	}
	hour, minute := int(text[0]-'0')*10+int(text[1]-'0'), int(text[3]-'0')*10+int(text[4]-'0')
	if hour > 23 || minute > 59 {
		return 0, false
	}

	return hour*60 + minute, true
}

// timeRange parses a range such as "09:00-17:00" into minutes after midnight.
func timeRange(text string) (start, end int, ok bool) {
	from, to, found := strings.Cut(text, "-")
	start, okStart := clock(from)
	end, okEnd := clock(to)

	return start, end, found && okStart && okEnd
}

// hours are a recipient's notification hours.
type hours struct {
	Enabled bool                `json:"enabled"`
	Days    map[string][]string `json:"days"`
}

func (h hours) hasRanges() bool {
	for _, ranges := range h.Days {
		if len(ranges) > 0 {
			return true
		}
	}

	return false
}

func (h hours) ranges(weekday int) [][2]int {
	var ranges [][2]int
	for _, r := range h.Days[weekdays[weekday]] {
		if start, end, ok := timeRange(r); ok {
			ranges = append(ranges, [2]int{start, end})
		}
	}

	return ranges
}

// includes reports whether at falls within the hours, in the timezone. A range that ends at or
// before its start runs past midnight.
func (h hours) includes(at time.Time, zone *time.Location) bool {
	local := at.In(zone)
	day := (int(local.Weekday()) + 6) % 7
	now := local.Hour()*60 + local.Minute()
	for _, r := range h.ranges(day) {
		if now >= r[0] && (r[1] <= r[0] || now < r[1]) {
			return true
		}
	}
	for _, r := range h.ranges((day + 6) % 7) {
		if r[1] <= r[0] && now < r[1] {
			return true
		}
	}

	return false
}

// MarshalJSON writes the days in weekday order, as Laravel PHP does.
func (h hours) MarshalJSON() ([]byte, error) {
	days := ordered{}
	for _, day := range weekdays {
		days = append(days, field{day, h.Days[day]})
	}

	return marshal(ordered{{"enabled", h.Enabled}, {"days", days}})
}

// storedPreferences are a recipient's saved switches, frequencies, timezone, notification hours
// and pause.
type storedPreferences struct {
	Choices     map[string]map[string]bool `json:"choices,omitzero"`
	Switches    map[string]bool            `json:"switches,omitzero"`
	Frequencies map[string]Frequency       `json:"frequencies,omitzero"`
	Timezone    string                     `json:"timezone,omitzero"`
	Hours       *hours                     `json:"hours,omitzero"`
	PausedUntil *time.Time                 `json:"paused_until,omitzero"`
}

func (s storedPreferences) timezone(cfg Preferences) *time.Location {
	if s.Timezone != "" {
		if zone, err := time.LoadLocation(s.Timezone); err == nil {
			return zone
		}
	}

	return cmp.Or(cfg.Timezone, time.UTC)
}

func (s storedPreferences) channelEnabled(cfg Preferences, key string) bool {
	channel, ok := cfg.channel(key)
	if !ok || channel.NoGlobalSwitch {
		return true
	}
	enabled, saved := s.Switches[key]

	return !saved || enabled
}

func (s storedPreferences) choice(cfg Preferences, key, channel string) bool {
	category, ok := cfg.category(key)
	if !ok || category.Locked {
		return true
	}
	if enabled, saved := s.Choices[key][channel]; saved {
		return enabled
	}

	return !category.OptIn
}

// allows reports whether a notification of the category may go out on the notification channel
// via, such as "mail". Missing, unlisted and locked categories, and channels that no preference
// channel covers, are always allowed.
func (s storedPreferences) allows(cfg Preferences, key, via string) bool {
	category, ok := cfg.category(key)
	if !ok {
		return true
	}
	channel, ok := cfg.channelFor(via)
	if !ok {
		return true
	}

	return category.Locked || !cfg.hasChannel(category, channel) ||
		s.channelEnabled(cfg, channel) && s.choice(cfg, key, channel)
}

// frequency returns the recipient's digest frequency for a category.
func (s storedPreferences) frequency(cfg Preferences, key string) Frequency {
	category, ok := cfg.category(key)
	if !ok || !cfg.offersDigest(category) {
		return Instant
	}
	if frequency, saved := s.Frequencies[key]; saved && slices.Contains(cfg.Frequencies, frequency) {
		return frequency
	}

	return Instant
}

// notificationHours returns the recipient's notification hours. Days they never changed use the
// configured days, or 07:00-22:00. Each day's ranges are a copy, so a caller that changes them
// changes neither the stored preferences nor the configuration.
func (s storedPreferences) notificationHours(cfg Preferences) hours {
	h := hours{Days: map[string][]string{}}
	if s.Hours != nil {
		h.Enabled = s.Hours.Enabled
	}
	for _, day := range weekdays {
		switch {
		case s.Hours != nil && s.Hours.Days[day] != nil:
			h.Days[day] = slices.Clone(s.Hours.Days[day])
		case cfg.NotificationHours.Days[day] != nil:
			h.Days[day] = slices.Clone(cfg.NotificationHours.Days[day])
		default:
			h.Days[day] = []string{"07:00-22:00"}
		}
	}

	return h
}

// pausedUntil returns the end of the pause active at at, or nil.
func (s storedPreferences) pausedUntil(cfg Preferences, at time.Time) *time.Time {
	if !cfg.Pause.Enabled || s.PausedUntil == nil || !s.PausedUntil.After(at) {
		return nil
	}

	return s.PausedUntil
}

func (s storedPreferences) withinNotificationHours(cfg Preferences, at time.Time) bool {
	if !cfg.NotificationHours.Enabled {
		return true
	}
	h := s.notificationHours(cfg)

	return !h.Enabled || !h.hasRanges() || h.includes(at, s.timezone(cfg))
}

// silences reports whether a notification of the category arrives quietly at at, during a pause
// or outside notification hours. Missing, unlisted and locked categories are never silenced.
func (s storedPreferences) silences(cfg Preferences, key string, at time.Time) bool {
	category, ok := cfg.category(key)

	return ok && !category.Locked && (s.pausedUntil(cfg, at) != nil || !s.withinNotificationHours(cfg, at))
}

// listing returns what the settings component reads, with labels passed through translate.
func (s storedPreferences) listing(cfg Preferences, translate func(string) string) ordered {
	channels := []any{}
	for _, channel := range cfg.Channels {
		if channel.Key == "*" {
			continue
		}
		channels = append(channels, ordered{
			{"key", channel.Key},
			{"label", translate(channel.Label)},
			{"globalSwitch", !channel.NoGlobalSwitch},
			{"enabled", s.channelEnabled(cfg, channel.Key)},
			{"digest", slices.Contains(cfg.DigestChannels, channel.Key)},
			{"inbox", slices.Contains(channel.Via, "inbox")},
			{"push", slices.Contains(channel.Via, "push")},
		})
	}

	optional := func(text string) any {
		if text == "" {
			return nil
		}

		return translate(text)
	}
	used := map[string]bool{}
	categories := []any{}
	for _, category := range cfg.Categories {
		var group any
		if category.Group != "" {
			used[category.Group], group = true, category.Group
		}
		choices := ordered{}
		for _, channel := range cfg.Channels {
			if cfg.hasChannel(category, channel.Key) {
				choices = append(choices, field{channel.Key, s.choice(cfg, category.Key, channel.Key)})
			}
		}
		var frequency any
		if cfg.offersDigest(category) {
			frequency = s.frequency(cfg, category.Key)
		}
		categories = append(categories, ordered{
			{"key", category.Key},
			{"label", translate(cmp.Or(category.Label, category.Key))},
			{"description", optional(category.Description)},
			{"group", group},
			{"locked", category.Locked},
			{"channels", choices},
			{"frequency", frequency},
		})
	}

	// Configured groups show in their order, then groups that only categories name.
	groups := []any{}
	listed := map[string]bool{}
	add := func(g Group) {
		if used[g.Key] && !listed[g.Key] {
			listed[g.Key] = true
			groups = append(groups, ordered{
				{"key", g.Key},
				{"label", translate(cmp.Or(g.Label, g.Key))},
				{"description", optional(g.Description)},
			})
		}
	}
	for _, g := range cfg.Groups {
		add(g)
	}
	for _, category := range cfg.Categories {
		add(Group{Key: category.Group})
	}

	var notificationHours any
	if cfg.NotificationHours.Enabled {
		notificationHours = s.notificationHours(cfg)
	}

	return ordered{
		{"channels", channels},
		{"groups", groups},
		{"categories", categories},
		{"frequencies", cfg.offeredFrequencies()},
		{"notificationHours", notificationHours},
	}
}

// preferenceUpdate is a change to a recipient's preferences, in the shape the settings component
// sends.
type preferenceUpdate struct {
	Preferences       map[string]map[string]bool `json:"preferences"`
	Channels          map[string]bool            `json:"channels"`
	Frequencies       map[string]string          `json:"frequencies"`
	Timezone          *string                    `json:"timezone"`
	NotificationHours *struct {
		Enabled *bool               `json:"enabled"`
		Days    map[string][]string `json:"days"`
	} `json:"notificationHours"`
}

func (u preferenceUpdate) hasChoices() bool {
	return len(u.Preferences) > 0 || len(u.Channels) > 0 || len(u.Frequencies) > 0 ||
		u.NotificationHours != nil && (u.NotificationHours.Enabled != nil || len(u.NotificationHours.Days) > 0)
}

// apply applies an update, or returns the first invalid field.
func (s *storedPreferences) apply(cfg Preferences, update preferenceUpdate) error {
	if update.Timezone != nil {
		if _, err := time.LoadLocation(*update.Timezone); err != nil || *update.Timezone == "" || *update.Timezone == "Local" {
			return invalidField("timezone", "Unknown timezone")
		}
		s.Timezone = *update.Timezone
	}
	for _, key := range sortedKeys(update.Frequencies) {
		frequency := Frequency(update.Frequencies[key])
		if !slices.Contains(cfg.offeredFrequencies(), frequency) {
			return invalidField("frequencies."+key, "Frequency is not offered")
		}
		if category, ok := cfg.category(key); ok && cfg.offersDigest(category) {
			s.Frequencies = setIn(s.Frequencies, key, frequency)
		}
	}
	for key, enabled := range update.Channels {
		if channel, ok := cfg.channel(key); ok && !channel.NoGlobalSwitch {
			s.Switches = setIn(s.Switches, key, enabled)
		}
	}
	for key, values := range update.Preferences {
		category, ok := cfg.category(key)
		if !ok || category.Locked {
			continue
		}
		for channel, enabled := range values {
			if cfg.hasChannel(category, channel) {
				s.Choices = setIn(s.Choices, key, setIn(s.Choices[key], channel, enabled))
			}
		}
	}
	if change := update.NotificationHours; change != nil {
		h := s.notificationHours(cfg)
		current, _ := marshal(h)
		if change.Enabled != nil {
			h.Enabled = *change.Enabled
		}
		for _, day := range sortedKeys(change.Days) {
			if !slices.Contains(weekdays[:], day) {
				return invalidField("notificationHours.days", "Unknown weekday")
			}
			ranges := slices.Clone(change.Days[day])
			for i, r := range ranges {
				if _, _, ok := timeRange(r); !ok {
					return invalidField(fmt.Sprintf("notificationHours.days.%s.%d", day, i), "Expected HH:MM-HH:MM")
				}
			}
			slices.Sort(ranges)
			h.Days[day] = ranges
		}
		if cfg.NotificationHours.Enabled {
			if !h.hasRanges() {
				return invalidField("notificationHours.days", "At least one day must have a range")
			}
			if changed, _ := marshal(h); string(changed) != string(current) {
				s.Hours = &h
			}
		}
	}

	return nil
}

func setIn[V any](m map[string]V, key string, value V) map[string]V {
	if m == nil {
		m = map[string]V{}
	}
	m[key] = value

	return m
}

// preferencesOf loads an owner's saved preferences. An owner who saved nothing gets the defaults.
func (c *center) preferencesOf(ctx context.Context, owner string) (storedPreferences, error) {
	var stored storedPreferences
	saved, err := db.Table("inertia_notification_preferences").WhereEq("owner", owner).Value[*string](tables(ctx), "settings")
	if err != nil && !db.IsNotFound(err) {
		return stored, err
	}
	if saved != nil {
		if err := json.Unmarshal([]byte(*saved), &stored); err != nil {
			return stored, fmt.Errorf("notifications: the saved preferences of %s don't decode: %w", owner, err)
		}
	}

	return stored, nil
}

// changePreferences changes an owner's preferences in a write transaction, moves their held
// digest notifications to match, and returns the preferences.
func (c *center) changePreferences(ctx context.Context, owner string, change func(s *storedPreferences) error) (storedPreferences, error) {
	return writeValue(ctx, func(ctx context.Context) (storedPreferences, error) {
		stored, err := c.preferencesOf(ctx, owner)
		if err != nil {
			return stored, err
		}
		// The change edits the maps in place, so the earlier preferences are read again.
		before, err := c.preferencesOf(ctx, owner)
		if err != nil {
			return stored, err
		}
		if err := change(&stored); err != nil {
			return stored, err
		}
		settings, err := marshal(stored)
		if err != nil {
			return stored, err
		}
		_, err = db.Table("inertia_notification_preferences").Upsert(ctx,
			[]db.Values{{"owner": owner, "settings": string(settings)}}, []string{"owner"}, []string{"settings"})
		if err != nil {
			return stored, err
		}

		return stored, c.reschedule(ctx, owner, before, stored)
	})
}

// pauseState returns the shared prop's pause field: the end of the recipient's pause and the
// menu entries, or nil when pausing is off.
func (c *center) pauseState(ctx context.Context, prefs storedPreferences) any {
	if !c.config.Preferences.Pause.Enabled {
		return nil
	}
	var until any
	if paused := prefs.pausedUntil(c.config.Preferences, date.Now(ctx)); paused != nil {
		until = iso(*paused)
	}

	return ordered{{"until", until}, {"presets", c.config.Preferences.pausePresets()}}
}
