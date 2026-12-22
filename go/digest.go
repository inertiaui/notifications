package notifications

import (
	"cmp"
	"context"
	"embed"
	"errors"
	"fmt"
	"io/fs"
	"slices"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/mail"
	"go.laravel.com/notification"

	"github.com/inertiaui/notifications/go/internal/recording"
)

// digestTable holds the channels that wait for a digest. Its times are Unix milliseconds, as in
// the Laravel Rust crate's table.
const digestTable = "inertia_notification_digests"

// DigestView is the view of the digest mail: mail/digest.html renders its HTML, and
// mail/digest.txt its plain text. Copy them into the application's views to change them, with
// laravel vendor:publish inertia-notifications mail.digest.
const DigestView = "inertia-notifications::mail.digest"

//go:embed views
var digestViews embed.FS

// Digest is the notification that sends a user the notifications that a channel held for them,
// such as one mail with the comments of the day. The inertia-notifications:send-digests command
// sends it through the application's notification channels, so a test may assert it with
// notificationtest:
//
//	sent.AssertSentTo(&user, func(d notificationtest.Sent[notifications.Digest[models.User]]) bool {
//		return d.Notification.Items[0].Title == "Sophie commented on your post"
//	})
type Digest[U any] struct {
	// Channel is the notification channel that held the notifications, such as "mail".
	Channel string
	// Items are the held notifications, oldest first.
	Items []DigestItem

	// message is the DigestMail of the mail channel, or the message of Config.DigestMessage.
	message any
}

// Messages returns the digest's mail, or its message on another channel.
func (d Digest[U]) Messages(context.Context, *U) (notification.Messages, error) {
	if d.message == nil {
		return notification.Messages{}, errors.New("notifications: the inertia-notifications:send-digests command sends digests")
	}
	if mailable, ok := d.message.(mail.Mailable); ok && d.Channel == "mail" {
		return notification.Messages{Mail: mailable}, nil
	}

	return notification.Messages{Channels: []any{d.message}}, nil
}

// DigestItem is a held notification in a digest, as the notification center shows it when the
// digest is sent.
type DigestItem struct {
	// ID is the notification's delivery ID, as in Message.ID.
	ID string
	// Type is the notification type, such as "comment-posted".
	Type string
	// Category is the notification's category.
	Category string
	// Channel is the notification channel that held it, such as "mail".
	Channel string
	// Message is the notification center's message of the notification, which is the latest when
	// Update changed it, or the held message when the notification center doesn't have it.
	Message Message
	// Title is the title as the user reads it: translated, with its placeholders replaced, and
	// with the actors of collapsed notifications in :actors.
	Title string
	// Body is the body as the user reads it, or empty.
	Body string
	// URL is the absolute URL of Message.URL, or empty without one or for one that isn't http or
	// https.
	URL string
	// Image is the absolute URL of Message.Image, or empty.
	Image string
	// Avatar is the absolute URL of the actor's avatar, or empty.
	Avatar string
	// Initials are the initials of the actor's name, which the mail shows without an avatar.
	Initials string
	// Time is when the notification was held, as the mail shows it in the user's timezone: the
	// time of day for today, the weekday and time within the past week, and the date before.
	Time string
	// CreatedAt is when the notification was held.
	CreatedAt time.Time
}

// DigestSection is a category of a digest mail.
type DigestSection struct {
	// Category is the category key.
	Category string
	// Label is the category's label, translated.
	Label string
	// Items are the category's notifications, newest first.
	Items []DigestItem
}

// DigestMail is the mail of a digest, which DigestView renders with the DigestMail as its data.
// Config.DigestMail may change it before it's sent. Its texts are translated with
// Config.Translate, with the recipient as the context's signed-in user.
type DigestMail struct {
	// Count is the number of notifications in the digest.
	Count int
	// Subject is the subject, such as "You have 5 new notifications".
	Subject string
	// Heading is the heading, such as "5 new notifications".
	Heading string
	// Lead counts the notifications of each category when the digest holds several categories,
	// such as "3 in Comments and 2 in Billing.", or is empty.
	Lead string
	// Sections are the digest's categories, in the order of Preferences.Categories.
	Sections []DigestSection
	// InboxURL is the page with every notification, which the button below the notifications
	// opens, or empty to leave the button out. It starts as Config.DigestInboxURL. A path is
	// sent as an absolute URL of the application.
	InboxURL string
	// InboxLabel is the button's label, "View all notifications".
	InboxLabel string
	// PreferencesURL is the page where the user changes their preferences, which the footer links
	// to, or empty to leave the link out. It starts as Config.DigestPreferencesURL. A path is sent
	// as an absolute URL of the application.
	PreferencesURL string
	// PreferencesLabel is the label of the footer's link, "Manage your preferences".
	PreferencesLabel string
	// Footer tells the user why they receive the mail: "You receive this digest because of your
	// notification preferences at :app.", with the application's name.
	Footer string
	// View is the view that renders the HTML body. Defaults to DigestView.
	View string
	// TextView is the view whose .txt file renders the plain text body. Defaults to DigestView.
	// Empty generates the text from View.
	TextView string
}

// Build returns the mail message, with the DigestMail as its views' data.
func (m DigestMail) Build(context.Context) mail.Message {
	return mail.Message{Subject: m.Subject, View: m.View, TextView: m.TextView, Data: m}
}

// registerDigests installs the digests in an application: the mail views, what notificationstest
// reads, and the function that sends a Digest to a user of type U.
func registerDigests[U any](app *laravel.Registrar, c *center) error {
	files, err := fs.Sub(digestViews, "views")
	if err != nil {
		return err
	}
	app.Views("inertia-notifications", files)
	app.Services(&recording.Digests{Held: c.held})
	c.digestLease = 5 * time.Minute
	c.sendDigest = func(ctx context.Context, user any, channel string, items []DigestItem, message any) error {
		if _, ok := user.(mail.Recipient); channel == "mail" && !ok {
			return fmt.Errorf("notifications: the digest mail needs a MailAddress method on %s", typeName[U]())
		}

		return notification.Send(ctx, Digest[U]{Channel: channel, Items: items, message: message}, user.(*U))
	}

	return nil
}

// holds reports whether digests hold the notification channel via for the category: whether
// the preference channel that controls it is a digest channel that the category offers. The
// inbox and its push never wait.
func (p Preferences) holds(category Category, via string) bool {
	if via == "inbox" || via == "push" {
		return false
	}
	channel, ok := p.channelFor(via)

	return ok && p.hasChannel(category, channel) && slices.Contains(p.DigestChannels, channel)
}

// digestClock returns the time of day of daily and weekly digests.
func (p Preferences) digestClock() (hour, minute int) {
	minutes, _ := clock(cmp.Or(p.DigestTime, "08:00"))

	return minutes / 60, minutes % 60
}

// wallClock returns the time of a date and time of day in a timezone. A time that a daylight
// saving gap skips moves forward by the gap, and a time that occurs twice is the earlier one, as
// Laravel PHP's Carbon and Laravel Rust's jiff choose. time.Date chooses either.
func wallClock(zone *time.Location, year int, month time.Month, day, hour, minute int) time.Time {
	naive := time.Date(year, month, day, hour, minute, 0, 0, time.UTC)
	_, before := naive.Add(-12 * time.Hour).In(zone).Zone()
	_, after := naive.Add(12 * time.Hour).In(zone).Zone()
	var found []time.Time
	for _, offset := range []int{before, after} {
		t := naive.Add(-time.Duration(offset) * time.Second).In(zone)
		if t.Hour() == hour && t.Minute() == minute {
			found = append(found, t)
		}
	}
	if len(found) == 0 {
		return naive.Add(-time.Duration(before) * time.Second).In(zone)
	}

	return slices.MinFunc(found, time.Time.Compare)
}

// nextDigest returns the time of the next digest of the frequency from at, in the recipient's
// timezone: at itself for Instant, the start of the next hour for Hourly, and the next
// DigestTime for Daily, on the DigestWeekday for Weekly. Notification hours and pauses apply
// after it.
func (s storedPreferences) nextDigest(cfg Preferences, frequency Frequency, at time.Time) time.Time {
	if frequency == Instant {
		return at
	}
	zone := s.timezone(cfg)
	local := at.In(zone)
	if frequency == Hourly {
		elapsed := time.Duration(local.Minute())*time.Minute + time.Duration(local.Second())*time.Second

		return at.Truncate(time.Second).Add(time.Hour - elapsed)
	}
	hour, minute := cfg.digestClock()
	year, month, day := local.Date()
	for i := 0; ; i++ {
		if frequency == Daily || time.Date(year, month, day+i, 12, 0, 0, 0, zone).Weekday() == cfg.DigestWeekday {
			if next := wallClock(zone, year, month, day+i, hour, minute); !next.Before(at) {
				return next
			}
		}
	}
}

// nextStart returns when the next range of the hours starts after at, in the timezone, or at
// when no day has a range.
func (h hours) nextStart(at time.Time, zone *time.Location) time.Time {
	year, month, day := at.In(zone).Date()
	for i := range 8 {
		weekday := (int(time.Date(year, month, day+i, 12, 0, 0, 0, zone).Weekday()) + 6) % 7
		var first time.Time
		for _, r := range h.ranges(weekday) {
			start := wallClock(zone, year, month, day+i, r[0]/60, r[0]%60)
			if start.After(at) && (first.IsZero() || start.Before(first)) {
				first = start
			}
		}
		if !first.IsZero() {
			return first
		}
	}

	return at
}

// deliveryTime returns the earliest time from at when the channels that digests hold reach the
// recipient: after the pause that is active then, and within their notification hours.
func (s storedPreferences) deliveryTime(cfg Preferences, at time.Time) time.Time {
	if until := s.pausedUntil(cfg, at); until != nil {
		at = *until
	}
	if s.withinNotificationHours(cfg, at) {
		return at
	}

	return s.notificationHours(cfg).nextStart(at, s.timezone(cfg))
}

// hold holds a channel of the message for the recipient's digest, when digests hold the channel
// of its category and the recipient receives the category in a digest, is outside their
// notification hours, or paused their notifications. A channel that is held already, such as by
// a retried job, keeps its place. It returns DecisionSend for a channel that doesn't wait.
func (c *center) hold(ctx context.Context, to recipient, m Message, channel string, unlessRead bool) (Decision, error) {
	cfg := c.config.Preferences
	category, ok := cfg.category(m.Category)
	if !ok || !cfg.holds(category, channel) {
		return DecisionSend, nil
	}
	owner := to.owner()
	// Without the inbox delivery's ID, the digest can't find the notification in the notification
	// center, so the channel is held under the ID of the job that runs it, or a new one.
	id := cmp.Or(m.ID, jobID(ctx))

	return writeValue(ctx, func(ctx context.Context) (Decision, error) {
		// The preferences are read in the write lock, so a change that moves the held
		// notifications can't miss this one.
		prefs, err := c.preferencesOf(ctx, owner)
		if err != nil {
			return "", err
		}
		if !prefs.allows(cfg, m.Category, channel) {
			return DecisionDisabled, nil
		}
		at := date.Now(ctx)
		frequency := prefs.frequency(cfg, m.Category)
		if frequency == Instant && !prefs.silences(cfg, m.Category, at) {
			return DecisionSend, nil
		}
		held, err := db.Table(digestTable).WhereEq("owner", owner).WhereEq("notification_id", id).
			WhereEq("channel", channel).Exists(ctx)
		if err != nil || held {
			return DecisionHeld, err
		}
		data, err := marshal(m)
		if err != nil {
			return "", err
		}
		digestAt := prefs.nextDigest(cfg, frequency, at)

		return DecisionHeld, db.Table(digestTable).Insert(ctx, db.Values{
			"owner": owner, "notification_id": id, "kind": cmp.Or(m.Type, "notification"),
			"category": m.Category, "channel": channel, "data": string(data), "unless_read": unlessRead,
			"in_inbox":  m.ID != "" && prefs.allows(cfg, m.Category, "inbox"),
			"digest_at": digestAt.UnixMilli(), "send_at": prefs.deliveryTime(cfg, digestAt).UnixMilli(),
			"created_at": at.UnixMilli(),
		})
	})
}

// reschedule moves an owner's held notifications after a change of their preferences, in the
// change's transaction. A new timezone moves every held notification to the next digest of its
// frequency, and a new frequency the notifications of its category, so a category that the user
// receives right away again goes out with the next run. A change of the notification hours or the
// pause moves each notification to when notifications reach the user again after its digest, or
// after now for a digest that came due meanwhile.
func (c *center) reschedule(ctx context.Context, owner string, before, after storedPreferences) error {
	cfg := c.config.Preferences
	timezoneChanged := before.timezone(cfg).String() != after.timezone(cfg).String()
	beforeHours, err := marshal(before.Hours)
	if err != nil {
		return err
	}
	afterHours, err := marshal(after.Hours)
	if err != nil {
		return err
	}
	scheduleChanged := string(beforeHours) != string(afterHours) || !equalTimes(before.PausedUntil, after.PausedUntil)

	type digest struct {
		Category string `db:"category"`
		DigestAt int64  `db:"digest_at"`
	}
	digests, err := db.Table(digestTable).Select("category", "digest_at").Distinct().
		WhereEq("owner", owner).Get[digest](ctx)
	if err != nil {
		return err
	}
	at := date.Now(ctx)
	for _, d := range digests {
		frequency := after.frequency(cfg, d.Category)
		reset := timezoneChanged || before.frequency(cfg, d.Category) != frequency
		if !reset && !scheduleChanged {
			continue
		}
		digestAt := time.UnixMilli(d.DigestAt)
		if reset {
			digestAt = after.nextDigest(cfg, frequency, at)
		}
		sendAt := after.deliveryTime(cfg, latest(digestAt, at))
		_, err := db.Table(digestTable).WhereEq("owner", owner).WhereEq("category", d.Category).
			WhereEq("digest_at", d.DigestAt).
			Update(ctx, db.Values{"digest_at": digestAt.UnixMilli(), "send_at": sendAt.UnixMilli()})
		if err != nil {
			return err
		}
	}

	return nil
}

// latest returns the later of two times.
func latest(a, b time.Time) time.Time {
	if a.After(b) {
		return a
	}

	return b
}
