package notifications_test

import (
	"context"
	"fmt"
	"slices"
	"strings"
	"testing"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/mail"
	"go.laravel.com/mailtest"
	"go.laravel.com/notification"
	"go.laravel.com/notificationtest"
	"go.laravel.com/sms"
	"go.laravel.com/smstest"
	"go.laravel.com/str"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
)

// The digest scenarios of rust/tests/preferences_digest.rs and tests/DigestTest.php.

func (u User) MailAddress() mail.Address {
	return mail.Address{Name: u.Name, Email: u.Email}
}

func (u User) SMSNumber() string {
	return "+15555550100"
}

// monday is Monday, November 16 2026, at 10:00 in New York.
var monday = time.Date(2026, 11, 16, 15, 0, 0, 0, time.UTC)

// digestPreferences offers digests of comments and reports, notification hours and pausing,
// and an SMS channel that digests may hold.
func digestPreferences(cfg *notifications.Config) {
	cfg.Preferences.Channels = append(cfg.Preferences.Channels, notifications.PreferenceChannel{
		Key: "sms", Label: "SMS", Via: []string{"sms"}, NoGlobalSwitch: true,
	})
	cfg.Preferences.Categories = []notifications.Category{
		{Key: "comments", Label: "Comments", Digest: true},
		{Key: "reports", Label: "Reports", Digest: true},
		{Key: "deployments", Label: "Deployments", Channels: []string{"inbox"}, Digest: true},
		{Key: "billing", Label: "Billing"},
		{Key: "security", Label: "Security", Locked: true, Digest: true},
	}
	cfg.Preferences.NotificationHours.Enabled = true
	cfg.Preferences.Pause.Enabled = true
	cfg.DigestMessage = func(_ context.Context, _ any, _ string, items []notifications.DigestItem) (any, error) {
		return sms.Text{Body: fmt.Sprintf("%d new notifications", len(items))}, nil
	}
}

// digestClient returns a client with the digest preferences at monday, and a user in New York.
func digestClient(t *testing.T, configure ...func(cfg *notifications.Config)) (*laraveltest.Client, User) {
	t.Helper()

	client := newClient(t, nil, append([]func(cfg *notifications.Config){digestPreferences}, configure...)...)
	client.TravelTo(monday)
	user := newUser(t, client, "taylor")
	update(t, client.Context(), &user, notifications.PreferenceChange{Timezone: "America/New_York"})

	return client, user
}

// update saves a change to the user's preferences.
func update(t *testing.T, ctx context.Context, user *User, change notifications.PreferenceChange) {
	t.Helper()

	if _, err := notifications.UpdatePreferences(ctx, user, change); err != nil {
		t.Fatal(err)
	}
}

// daily lets the user receive comments in a daily digest.
var daily = notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{"comments": notifications.Daily}}

// comment is a comment notification with a delivery ID.
func comment(title string) notifications.Message {
	return notifications.Message{ID: str.UUID(), Title: title, Body: "Looks <great>", URL: "/issues/42", Category: "comments"}
}

// notify sends the message to the user's notification center, and decides its channel.
func notify(t *testing.T, ctx context.Context, user *User, message notifications.Message, channel string) notifications.Decision {
	t.Helper()

	send(t, ctx, user, message)

	return decide(t, ctx, user, message, channel)
}

func decide(t *testing.T, ctx context.Context, user *User, message notifications.Message, channel string) notifications.Decision {
	t.Helper()

	decision, err := notifications.Decide(ctx, user, message, channel)
	if err != nil {
		t.Fatal(err)
	}

	return decision
}

// sendDigests runs the digest command at a time.
func sendDigests(t *testing.T, client *laraveltest.Client, at time.Time) *laraveltest.CommandResult {
	t.Helper()

	client.TravelTo(at)

	return client.Command("inertia-notifications:send-digests").AssertSuccessful()
}

// heldRow is a row of the digest table.
type heldRow struct {
	NotificationID string `db:"notification_id"`
	Channel        string `db:"channel"`
	UnlessRead     bool   `db:"unless_read"`
	InInbox        bool   `db:"in_inbox"`
	DigestAt       int64  `db:"digest_at"`
	SendAt         int64  `db:"send_at"`
	CreatedAt      int64  `db:"created_at"`
}

func heldRows(t *testing.T, ctx context.Context) []heldRow {
	t.Helper()

	rows, err := db.Table("inertia_notification_digests").
		Select("notification_id", "channel", "unless_read", "in_inbox", "digest_at", "send_at", "created_at").
		OrderBy("id").Get[heldRow](ctx)
	if err != nil {
		t.Fatal(err)
	}

	return rows
}

// sendAt returns when the digest of the user's only held notification goes out.
func sendAt(t *testing.T, ctx context.Context, user *User) string {
	t.Helper()

	held := notificationstest.Held(t, ctx, user)
	if len(held) != 1 {
		t.Fatalf("%d notifications are held, want 1: %v", len(held), held)
	}

	return held[0]["sendAt"].(string)
}

// lines returns the lines of a text without the blank ones.
func lines(text string) []string {
	return slices.DeleteFunc(strings.Split(text, "\n"), func(line string) bool { return strings.TrimSpace(line) == "" })
}

func TestDecideHoldsADigestChannelForEachReason(t *testing.T) {
	pause := func(t *testing.T, ctx context.Context, user *User) {
		if err := notifications.Pause(ctx, user, monday.Add(time.Hour)); err != nil {
			t.Fatal(err)
		}
	}
	for _, tc := range []struct {
		name     string
		prepare  func(t *testing.T, ctx context.Context, user *User)
		category string
		channel  string
		want     notifications.Decision
	}{
		{name: "an instant category", category: "comments", channel: "mail", want: notifications.DecisionSend},
		{
			name: "a daily category", category: "comments", channel: "mail", want: notifications.DecisionHeld,
			prepare: func(t *testing.T, ctx context.Context, user *User) { update(t, ctx, user, daily) },
		},
		{
			name: "outside the notification hours", category: "comments", channel: "mail", want: notifications.DecisionHeld,
			prepare: func(t *testing.T, ctx context.Context, user *User) {
				enabled := true
				update(t, ctx, user, notifications.PreferenceChange{NotificationHours: &notifications.HoursChange{
					Enabled: &enabled, Days: map[string][]string{"monday": {"11:00-17:00"}},
				}})
			},
		},
		{name: "during a pause", category: "comments", channel: "mail", want: notifications.DecisionHeld, prepare: pause},
		{name: "a category without digests during a pause", category: "billing", channel: "mail", want: notifications.DecisionHeld, prepare: pause},
		{name: "a locked category during a pause", category: "security", channel: "mail", want: notifications.DecisionSend, prepare: pause},
		{name: "an unlisted category during a pause", category: "other", channel: "mail", want: notifications.DecisionSend, prepare: pause},
		{name: "a category that doesn't offer mail during a pause", category: "deployments", channel: "mail", want: notifications.DecisionSend, prepare: pause},
		{
			name: "a channel that digests don't hold", category: "comments", channel: "sms", want: notifications.DecisionSend,
			prepare: func(t *testing.T, ctx context.Context, user *User) { update(t, ctx, user, daily) },
		},
		{
			name: "a channel the user turned off", category: "comments", channel: "mail", want: notifications.DecisionDisabled,
			prepare: func(t *testing.T, ctx context.Context, user *User) {
				update(t, ctx, user, daily)
				update(t, ctx, user, notifications.PreferenceChange{Categories: map[string]map[string]bool{"comments": {"mail": false}}})
			},
		},
	} {
		t.Run(tc.name, func(t *testing.T) {
			client, user := digestClient(t)
			ctx := client.Context()
			if tc.prepare != nil {
				tc.prepare(t, ctx, &user)
			}
			message := comment("Sophie commented on issue #42")
			message.Category = tc.category

			if got := notify(t, ctx, &user, message, tc.channel); got != tc.want {
				t.Fatalf("Decide gives %q, want %q", got, tc.want)
			}
			// The notification center stores each notification right away.
			notificationstest.AssertInboxMessage(t, ctx, &user, "Sophie commented on issue #42")
			if tc.want == notifications.DecisionHeld {
				notificationstest.AssertHeldForDigest(t, ctx, &user, "Sophie commented on issue #42")
			} else {
				notificationstest.AssertNothingHeldForDigest(t, ctx, &user)
			}
		})
	}
}

func TestAHeldChannelRemembersItsDigest(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, daily)
	message := comment("Sophie commented on issue #42")
	send(t, ctx, &user, message)

	// A retried job holds the channel once.
	for range 2 {
		if got := decide(t, ctx, &user, message, "mail"); got != notifications.DecisionHeld {
			t.Fatalf("Decide gives %q, want held", got)
		}
	}
	waiting := comment("Sophie replied")
	waiting.UnlessReadWithin, waiting.WaitingChannels = 10*time.Minute, []string{"mail"}
	notify(t, ctx, &user, waiting, "mail")
	unstored := comment("Sophie mentioned you")
	unstored.ID = ""
	decide(t, ctx, &user, unstored, "mail")

	rows := heldRows(t, ctx)
	if len(rows) != 3 {
		t.Fatalf("%d rows are held, want 3", len(rows))
	}
	digestAt := time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC).UnixMilli()
	for i, want := range []heldRow{
		{NotificationID: message.ID, Channel: "mail", InInbox: true},
		{NotificationID: waiting.ID, Channel: "mail", UnlessRead: true, InInbox: true},
		{Channel: "mail"},
	} {
		want.DigestAt, want.SendAt, want.CreatedAt = digestAt, digestAt, monday.UnixMilli()
		if want.NotificationID == "" {
			want.NotificationID = rows[i].NotificationID
		}
		if rows[i] != want {
			t.Errorf("row %d is %+v, want %+v", i, rows[i], want)
		}
	}
	if held := notificationstest.Held(t, ctx, &user); held[0]["sendAt"] != "2026-11-17T13:00:00+00:00" ||
		!slices.Equal(held[0]["channels"].([]any), []any{"mail"}) {
		t.Errorf("the held notification is %v", held[0])
	}
}

func TestAWaitingChannelSendsWhenTheUserTurnedOffTheNotificationCenter(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, notifications.PreferenceChange{Categories: map[string]map[string]bool{"comments": {"inbox": false}}})
	waiting := comment("Sophie replied")
	waiting.UnlessReadWithin, waiting.WaitingChannels = 10*time.Minute, []string{"mail"}
	send(t, ctx, &user, waiting)
	notificationstest.AssertNoInboxMessages(t, ctx, &user)

	// Nothing was stored to read, so the mail goes out once the wait ends.
	client.Travel(10 * time.Minute)
	if got := decide(t, ctx, &user, waiting, "mail"); got != notifications.DecisionSend {
		t.Errorf("Decide gives %q, want send", got)
	}
}

func TestDigestTimes(t *testing.T) {
	at := func(text string) time.Time {
		parsed, err := time.Parse(time.RFC3339, text)
		if err != nil {
			t.Fatal(err)
		}

		return parsed
	}
	for _, tc := range []struct {
		name      string
		timezone  string
		frequency notifications.Frequency
		at        string
		configure func(cfg *notifications.Config)
		want      string
	}{
		{name: "hourly", timezone: "UTC", frequency: notifications.Hourly, at: "2026-11-16T10:15:30Z", want: "2026-11-16T11:00:00Z"},
		{name: "hourly at half past in Kolkata", timezone: "Asia/Kolkata", frequency: notifications.Hourly, at: "2026-11-16T04:45:00Z", want: "2026-11-16T05:30:00Z"},
		{name: "hourly at the start of an hour", timezone: "Asia/Kolkata", frequency: notifications.Hourly, at: "2026-11-16T05:30:00Z", want: "2026-11-16T06:30:00Z"},
		{name: "hourly as daylight saving time ends", timezone: "America/New_York", frequency: notifications.Hourly, at: "2026-11-01T05:45:00Z", want: "2026-11-01T06:00:00Z"},
		{name: "daily", timezone: "America/New_York", frequency: notifications.Daily, at: "2026-11-16T15:00:00Z", want: "2026-11-17T13:00:00Z"},
		{name: "daily before the digest time", timezone: "Europe/Amsterdam", frequency: notifications.Daily, at: "2026-11-17T06:00:00Z", want: "2026-11-17T07:00:00Z"},
		{name: "daily at the digest time", timezone: "Europe/Amsterdam", frequency: notifications.Daily, at: "2026-11-17T07:00:00Z", want: "2026-11-17T07:00:00Z"},
		{name: "daily as daylight saving time starts", timezone: "Europe/Amsterdam", frequency: notifications.Daily, at: "2026-03-28T20:00:00Z", want: "2026-03-29T06:00:00Z"},
		{name: "daily as daylight saving time ends", timezone: "America/New_York", frequency: notifications.Daily, at: "2026-10-31T15:00:00Z", want: "2026-11-01T13:00:00Z"},
		{
			name: "daily at a time that daylight saving time skips", timezone: "Europe/Amsterdam", frequency: notifications.Daily,
			at: "2026-03-28T20:00:00Z", configure: digestTime("02:30"), want: "2026-03-29T01:30:00Z",
		},
		{
			name: "daily at a time that daylight saving time skips in New York", timezone: "America/New_York", frequency: notifications.Daily,
			at: "2026-03-07T20:00:00Z", configure: digestTime("02:30"), want: "2026-03-08T07:30:00Z",
		},
		{
			name: "daily at a time that occurs twice", timezone: "Europe/Amsterdam", frequency: notifications.Daily,
			at: "2026-10-24T20:00:00Z", configure: digestTime("02:30"), want: "2026-10-25T00:30:00Z",
		},
		{
			name: "daily at a time that occurs twice in New York", timezone: "America/New_York", frequency: notifications.Daily,
			at: "2026-10-31T20:00:00Z", configure: digestTime("01:30"), want: "2026-11-01T05:30:00Z",
		},
		{name: "weekly on a Monday after the digest time", timezone: "America/New_York", frequency: notifications.Weekly, at: "2026-11-16T15:00:00Z", want: "2026-11-23T13:00:00Z"},
		{name: "weekly on a Monday before the digest time", timezone: "America/New_York", frequency: notifications.Weekly, at: "2026-11-16T12:00:00Z", want: "2026-11-16T13:00:00Z"},
		{name: "weekly on a Sunday", timezone: "America/New_York", frequency: notifications.Weekly, at: "2026-11-22T12:00:00Z", want: "2026-11-23T13:00:00Z"},
		{
			name: "weekly on the configured day and time", timezone: "America/New_York", frequency: notifications.Weekly,
			at: "2026-11-16T15:00:00Z", want: "2026-11-20T23:00:00Z",
			configure: func(cfg *notifications.Config) {
				cfg.Preferences.DigestTime, cfg.Preferences.DigestWeekday = "18:00", time.Friday
			},
		},
	} {
		t.Run(tc.name, func(t *testing.T) {
			client, user := digestClient(t, func(cfg *notifications.Config) {
				if tc.configure != nil {
					tc.configure(cfg)
				}
			})
			ctx := client.Context()
			client.TravelTo(at(tc.at))
			update(t, ctx, &user, notifications.PreferenceChange{
				Timezone: tc.timezone, Frequencies: map[string]notifications.Frequency{"comments": tc.frequency},
			})
			if got := notify(t, ctx, &user, comment("Sophie commented on issue #42"), "mail"); got != notifications.DecisionHeld {
				t.Fatalf("Decide gives %q, want held", got)
			}

			want := at(tc.want).UnixMilli()
			if row := heldRows(t, ctx)[0]; row.DigestAt != want || row.SendAt != want {
				t.Errorf("the digest is at %v and sent at %v, want %v",
					time.UnixMilli(row.DigestAt).UTC(), time.UnixMilli(row.SendAt).UTC(), tc.want)
			}
		})
	}
}

func digestTime(clock string) func(cfg *notifications.Config) {
	return func(cfg *notifications.Config) { cfg.Preferences.DigestTime = clock }
}

func TestHeldMailWaitsForTheNotificationHoursAndThePause(t *testing.T) {
	client, user := digestClient(t, func(cfg *notifications.Config) {
		cfg.Preferences.NotificationHours.Days = map[string][]string{}
		for _, day := range []string{"monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"} {
			cfg.Preferences.NotificationHours.Days[day] = []string{"09:00-17:00"}
		}
	})
	ctx := client.Context()
	// Saturday at 21:00 in Amsterdam, the night before daylight saving time starts.
	now := time.Date(2026, 3, 28, 20, 0, 0, 0, time.UTC)
	client.TravelTo(now)
	enabled := true
	update(t, ctx, &user, notifications.PreferenceChange{
		Timezone: "Europe/Amsterdam", NotificationHours: &notifications.HoursChange{Enabled: &enabled},
	})

	notify(t, ctx, &user, comment("Sophie commented on issue #42"), "mail")
	if got := sendAt(t, ctx, &user); got != "2026-03-29T07:00:00+00:00" {
		t.Errorf("outside the hours, the mail waits until %s, want the next start at 09:00", got)
	}

	// A pause that ends after the hours end sends the mail when the next hours start.
	if err := notifications.Pause(ctx, &user, time.Date(2026, 3, 29, 16, 30, 0, 0, time.UTC)); err != nil {
		t.Fatal(err)
	}
	if got := sendAt(t, ctx, &user); got != "2026-03-30T07:00:00+00:00" {
		t.Errorf("after the pause, the mail waits until %s, want 09:00 on Monday", got)
	}

	// A pause that ends within the hours sends the mail at its end.
	if err := notifications.Pause(ctx, &user, time.Date(2026, 3, 29, 10, 0, 0, 0, time.UTC)); err != nil {
		t.Fatal(err)
	}
	if got := sendAt(t, ctx, &user); got != "2026-03-29T10:00:00+00:00" {
		t.Errorf("after the pause, the mail waits until %s, want the end of the pause", got)
	}
}

func TestResumingMakesTheMailThatThePauseHeldDue(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{"reports": notifications.Daily}})
	if err := notifications.Pause(ctx, &user, monday.Add(2*time.Hour)); err != nil {
		t.Fatal(err)
	}
	notify(t, ctx, &user, comment("Sophie commented on issue #42"), "mail")
	report := comment("Weekly report")
	report.Category = "reports"
	notify(t, ctx, &user, report, "mail")
	sendAts := func() []string {
		var at []string
		for _, held := range notificationstest.Held(t, ctx, &user) {
			at = append(at, held["sendAt"].(string))
		}

		return at
	}
	if got := sendAts(); !slices.Equal(got, []string{"2026-11-16T17:00:00+00:00", "2026-11-17T13:00:00+00:00"}) {
		t.Errorf("the held mail is sent at %v", got)
	}

	if err := notifications.Resume(ctx, &user); err != nil {
		t.Fatal(err)
	}
	// The digest that the pause held comes due, and the other keeps its time.
	if got := sendAts(); !slices.Equal(got, []string{"2026-11-16T15:00:00+00:00", "2026-11-17T13:00:00+00:00"}) {
		t.Errorf("after resuming, the held mail is sent at %v", got)
	}

	mails := mailtest.New(client)
	sendDigests(t, client, monday).AssertErrorOutputContains("Sent 1 digests.")
	if sent := mails.Sent[notifications.DigestMail](); len(sent) != 1 || sent[0].Mailable.Sections[0].Items[0].Title != "Sophie commented on issue #42" {
		t.Errorf("the digests are %v", mails.Emails())
	}
	notificationstest.AssertNotHeldForDigest(t, ctx, &user, "Sophie commented on issue #42")
	notificationstest.AssertHeldForDigest(t, ctx, &user, "Weekly report")
}

func TestAPauseHoldsMailThatCameDueAndResumingSendsIt(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	mails := mailtest.New(client)
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Hello"), "mail")
	// Back to instant, the held mail goes out with the next run.
	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{"comments": notifications.Instant}})
	if got := sendAt(t, ctx, &user); got != "2026-11-16T15:00:00+00:00" {
		t.Errorf("back to instant, the mail waits until %s", got)
	}
	if err := notifications.Pause(ctx, &user, time.Date(2026, 11, 20, 9, 0, 0, 0, time.UTC)); err != nil {
		t.Fatal(err)
	}
	sendDigests(t, client, monday).AssertErrorOutputContains("Sent 0 digests.")
	mails.AssertNothingSent()

	if err := notifications.Resume(ctx, &user); err != nil {
		t.Fatal(err)
	}
	sendDigests(t, client, monday).AssertErrorOutputContains("Sent 1 digests.")
	if sent := mails.Sent[notifications.DigestMail](); len(sent) != 1 || sent[0].Mailable.Sections[0].Items[0].Title != "Hello" {
		t.Errorf("the digests are %v", mails.Emails())
	}
}

func TestTheCommandMovesMailThatCameDueDuringAPause(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	mails := mailtest.New(client)
	until := monday.Add(time.Hour)
	if err := notifications.Pause(ctx, &user, until); err != nil {
		t.Fatal(err)
	}
	notify(t, ctx, &user, comment("Hello"), "mail")
	// The mail came due while the pause started, such as when the application offered pausing
	// after it was held.
	if _, err := db.Table("inertia_notification_digests").Update(ctx, db.Values{"send_at": monday.UnixMilli()}); err != nil {
		t.Fatal(err)
	}

	sendDigests(t, client, monday).AssertErrorOutputContains("Sent 0 digests.")
	mails.AssertNothingSent()
	if got := sendAt(t, ctx, &user); got != "2026-11-16T16:00:00+00:00" {
		t.Errorf("the mail waits until %s, want the end of the pause", got)
	}
	sendDigests(t, client, until).AssertErrorOutputContains("Sent 1 digests.")
}

func TestTurningNotificationHoursOffMakesTheMailThatTheyHeldDue(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	enabled, disabled := true, false
	update(t, ctx, &user, notifications.PreferenceChange{NotificationHours: &notifications.HoursChange{
		Enabled: &enabled, Days: map[string][]string{"monday": {"11:00-17:00"}},
	}})
	notify(t, ctx, &user, comment("Hello"), "mail")
	if got := sendAt(t, ctx, &user); got != "2026-11-16T16:00:00+00:00" {
		t.Errorf("the mail waits until %s, want 11:00 in New York", got)
	}

	update(t, ctx, &user, notifications.PreferenceChange{NotificationHours: &notifications.HoursChange{Enabled: &disabled}})
	if got := sendAt(t, ctx, &user); got != "2026-11-16T15:00:00+00:00" {
		t.Errorf("without the hours, the mail waits until %s, want now", got)
	}
	mails := mailtest.New(client)
	sendDigests(t, client, monday).AssertErrorOutputContains("Sent 1 digests.")
	if len(mails.Emails()) != 1 {
		t.Errorf("%d digests were sent, want 1", len(mails.Emails()))
	}
}

func TestANewFrequencyOrTimezoneMovesTheHeldMail(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{
		"comments": notifications.Daily, "reports": notifications.Daily,
	}})
	notify(t, ctx, &user, comment("A comment"), "mail")
	report := comment("A report")
	report.Category = "reports"
	notify(t, ctx, &user, report, "mail")
	sendAts := func() []string {
		var at []string
		for _, held := range notificationstest.Held(t, ctx, &user) {
			at = append(at, held["title"].(string)+" at "+held["sendAt"].(string))
		}

		return at
	}

	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{"comments": notifications.Weekly}})
	if got, want := sendAts(), []string{"A comment at 2026-11-23T13:00:00+00:00", "A report at 2026-11-17T13:00:00+00:00"}; !slices.Equal(got, want) {
		t.Errorf("after a new frequency, the held mail is %v, want %v", got, want)
	}
	update(t, ctx, &user, notifications.PreferenceChange{Timezone: "Europe/Amsterdam"})
	if got, want := sendAts(), []string{"A comment at 2026-11-23T07:00:00+00:00", "A report at 2026-11-17T07:00:00+00:00"}; !slices.Equal(got, want) {
		t.Errorf("after a new timezone, the held mail is %v, want %v", got, want)
	}
	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{"comments": notifications.Instant}})
	if got, want := sendAts(), []string{"A comment at 2026-11-16T15:00:00+00:00", "A report at 2026-11-17T07:00:00+00:00"}; !slices.Equal(got, want) {
		t.Errorf("back to instant, the held mail is %v, want %v", got, want)
	}
}

func TestTheDigestLeavesOutWhatTheUserShouldNoLongerReceive(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{
		"comments": notifications.Daily, "reports": notifications.Daily,
	}})
	held := func(message notifications.Message) notifications.Message {
		t.Helper()
		if got := notify(t, ctx, &user, message, "mail"); got != notifications.DecisionHeld {
			t.Fatalf("Decide for %q gives %q, want held", message.Title, got)
		}

		return message
	}

	held(comment("Kept"))
	read := held(comment("Read without waiting"))
	waiting := comment("Read while waiting")
	waiting.UnlessReadWithin, waiting.WaitingChannels = 10*time.Minute, []string{"mail"}
	held(waiting)
	retracted := comment("Retracted")
	retracted.Key = "retracted"
	held(retracted)
	mailOnly := comment("Only by mail")
	mailOnly.ID = ""
	if got := decide(t, ctx, &user, mailOnly, "mail"); got != notifications.DecisionHeld {
		t.Fatalf("Decide for a notification without an ID gives %q", got)
	}
	updated := comment("Before the update")
	updated.Key = "updated"
	held(updated)
	for _, title := range []string{"Build 1 failed", "Build 2 failed"} {
		build := comment(title)
		build.Key = "build"
		held(build)
	}
	for _, name := range []string{"Sam", "Bo"} {
		collapsing := comment(":actors commented on issue #7")
		collapsing.Group, collapsing.Collapse, collapsing.Actor = "issue-7", time.Hour, &notifications.Actor{Name: name}
		held(collapsing)
	}
	report := comment("Weekly report")
	report.Category = "reports"
	held(report)

	for _, err := range []error{
		func() error { _, err := notifications.MarkAsRead(ctx, &user, read.ID); return err }(),
		func() error { _, err := notifications.MarkAsRead(ctx, &user, waiting.ID); return err }(),
		func() error { _, err := notifications.RetractFor(ctx, &user, "retracted"); return err }(),
		func() error {
			_, err := notifications.UpdateFor(ctx, &user, "updated", notifications.Message{Title: "After the update", Category: "comments"})
			return err
		}(),
	} {
		if err != nil {
			t.Fatal(err)
		}
	}
	update(t, ctx, &user, notifications.PreferenceChange{Categories: map[string]map[string]bool{"reports": {"mail": false}}})

	mails := mailtest.New(client)
	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC)).AssertErrorOutputContains("Sent 1 digests.")
	sent := mails.Sent[notifications.DigestMail]()
	if len(sent) != 1 || len(sent[0].Mailable.Sections) != 1 {
		t.Fatalf("the digests are %v", mails.Emails())
	}
	var titles []string
	for _, item := range sent[0].Mailable.Sections[0].Items {
		titles = append(titles, item.Title)
	}
	want := []string{"Bo and Sam commented on issue #7", "Build 2 failed", "After the update", "Only by mail", "Read without waiting", "Kept"}
	if !slices.Equal(titles, want) {
		t.Errorf("the digest holds %q, want %q", titles, want)
	}
	notificationstest.AssertNothingHeldForDigest(t, ctx, &user)
}

func TestNoDigestGoesOutWhenItLeavesOutEveryNotification(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, daily)
	retracted := comment("Retracted")
	retracted.Key = "retracted"
	notify(t, ctx, &user, retracted, "mail")
	if _, err := notifications.RetractFor(ctx, &user, "retracted"); err != nil {
		t.Fatal(err)
	}

	mails := mailtest.New(client)
	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC)).AssertErrorOutputContains("Sent 0 digests.")
	mails.AssertNothingSent()
	notificationstest.AssertNothingHeldForDigest(t, ctx, &user)
}

func TestTheDigestsOfADeletedUserAreForgotten(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Hello"), "mail")
	if _, err := db.Table("users").WhereEq("id", user.ID).Delete(ctx); err != nil {
		t.Fatal(err)
	}

	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC)).
		AssertErrorOutputContains("Sent 0 digests.").AssertErrorOutputMissing("failed")
	if rows := heldRows(t, ctx); len(rows) != 0 {
		t.Errorf("%d rows of a deleted user are still held", len(rows))
	}
}

func TestTheCommandSendsOneDigestPerUserAndChannel(t *testing.T) {
	smsFails := true
	client, taylor := digestClient(t, func(cfg *notifications.Config) {
		cfg.Preferences.DigestChannels = []string{"mail", "sms"}
		cfg.DigestMessage = func(_ context.Context, _ any, channel string, items []notifications.DigestItem) (any, error) {
			if smsFails {
				smsFails = false

				return nil, fmt.Errorf("the SMS provider is offline")
			}

			return sms.Text{Body: fmt.Sprintf("%d new notifications", len(items))}, nil
		}
	})
	ctx := client.Context()
	sophie := newUser(t, client, "sophie")
	update(t, ctx, &taylor, daily)
	update(t, ctx, &sophie, notifications.PreferenceChange{Timezone: "Europe/Amsterdam", Frequencies: daily.Frequencies})
	for _, to := range []struct {
		user   *User
		titles []string
	}{{&taylor, []string{"First for Taylor", "Second for Taylor"}}, {&sophie, []string{"For Sophie"}}} {
		for _, title := range to.titles {
			message := comment(title)
			send(t, ctx, to.user, message)
			for _, channel := range []string{"mail", "sms"} {
				if got := decide(t, ctx, to.user, message, channel); got != notifications.DecisionHeld {
					t.Fatalf("Decide for %s gives %q", channel, got)
				}
			}
		}
	}
	mails, texts := mailtest.New(client), smstest.New(client)
	day := time.Date(2026, 11, 17, 0, 0, 0, 0, time.UTC)

	sendDigests(t, client, day.Add(7*time.Hour-time.Minute)).AssertErrorOutputContains("Sent 0 digests.")
	// Sophie's digests go out at 08:00 in Amsterdam. Her SMS fails and waits for the next run.
	sendDigests(t, client, day.Add(7*time.Hour)).
		AssertErrorOutputContains("Sent 1 digests.").AssertErrorOutputContains("1 digests failed and wait for the next run.")
	texts.AssertSentTimes(0)
	sendDigests(t, client, day.Add(7*time.Hour+time.Minute)).AssertErrorOutputContains("Sent 1 digests.")
	texts.AssertSentTimes(1)
	// Taylor's go out at 08:00 in New York, with both notifications in one mail and one SMS.
	sendDigests(t, client, day.Add(13*time.Hour)).AssertErrorOutputContains("Sent 1 digests.")
	sendDigests(t, client, day.Add(13*time.Hour+time.Minute)).AssertErrorOutputContains("Sent 0 digests.")

	sent := mails.Sent[notifications.DigestMail]()
	if len(sent) != 2 || !sent[0].HasTo(sophie.Email) || !sent[1].HasTo(taylor.Email) ||
		sent[0].Mailable.Count != 1 || sent[1].Mailable.Count != 2 {
		t.Errorf("the digest mails are %v", mails.Emails())
	}
	texts.AssertSentTimes(2)
	texts.AssertSent(func(message sms.Message) bool { return message.Text == "2 new notifications" })
	notificationstest.AssertNothingHeldForDigest(t, ctx, &taylor)
	notificationstest.AssertNothingHeldForDigest(t, ctx, &sophie)
}

func TestARunSkipsTheDigestThatAnotherRunSends(t *testing.T) {
	var client *laraveltest.Client
	var user User
	runs := 0
	client, user = digestClient(t, func(cfg *notifications.Config) {
		cfg.DigestMail = func(context.Context, any, *notifications.DigestMail) error {
			if runs++; runs == 1 {
				// A notification that comes due while the first run sends waits for the next run,
				// so the user doesn't receive two digests at once.
				notify(t, client.Context(), &user, comment("While the first run sends"), "mail")
				client.Command("inertia-notifications:send-digests").AssertSuccessful().AssertErrorOutputContains("Sent 0 digests.")
			}

			return nil
		}
	})
	ctx := client.Context()
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Hello"), "mail")
	mails := mailtest.New(client)
	due := time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC)

	sendDigests(t, client, due).AssertErrorOutputContains("Sent 1 digests.")
	if runs != 1 || len(mails.Emails()) != 1 {
		t.Errorf("the digest was built %d times and sent %d times, want once", runs, len(mails.Emails()))
	}
	notificationstest.AssertNotHeldForDigest(t, ctx, &user, "Hello")
	notificationstest.AssertHeldForDigest(t, ctx, &user, "While the first run sends")

	sendDigests(t, client, due).AssertErrorOutputContains("Sent 1 digests.")
	if sent := mails.Sent[notifications.DigestMail](); len(sent) != 2 || sent[1].Mailable.Sections[0].Items[0].Title != "While the first run sends" {
		t.Errorf("the digests are %v", mails.Emails())
	}
}

func TestARunKeepsItsClaimWhileItSendsLongerThanTheLease(t *testing.T) {
	var client *laraveltest.Client
	runs := 0
	client, user := digestClient(t, func(cfg *notifications.Config) {
		cfg.DigestMail = func(context.Context, any, *notifications.DigestMail) error {
			if runs++; runs == 1 {
				// Wait through two leases, while the run renews its own.
				time.Sleep(700 * time.Millisecond)
				client.Command("inertia-notifications:send-digests").AssertSuccessful().AssertErrorOutputContains("Sent 0 digests.")
			}

			return nil
		}
	})
	ctx := client.Context()
	notifications.SetDigestLease(ctx, 300*time.Millisecond)
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Hello"), "mail")
	mails := mailtest.New(client)

	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC)).AssertErrorOutputContains("Sent 1 digests.")
	if runs != 1 || len(mails.Emails()) != 1 {
		t.Errorf("the digest was built %d times and sent %d times, want once", runs, len(mails.Emails()))
	}
}

func TestARunTakesOverTheLeaseOfARunThatStopped(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Hello"), "mail")
	mails := mailtest.New(client)
	due := time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC)
	lease := func(until time.Time) {
		_, err := db.Table("inertia_notification_digests").Update(ctx, db.Values{"lease": "another-run", "lease_until": until.UnixMilli()})
		if err != nil {
			t.Fatal(err)
		}
	}

	// Leases expire by the database's clock, not the application's.
	lease(time.Now().Add(time.Hour))
	sendDigests(t, client, due).AssertErrorOutputContains("Sent 0 digests.")
	mails.AssertNothingSent()

	lease(time.Now().Add(-time.Second))
	sendDigests(t, client, due).AssertErrorOutputContains("Sent 1 digests.")
	if len(mails.Emails()) != 1 {
		t.Errorf("%d digests were sent, want 1", len(mails.Emails()))
	}
	notificationstest.AssertNothingHeldForDigest(t, ctx, &user)
}

func TestTheDigestMailListsEachCategoryNewestFirst(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{
		"comments": notifications.Daily, "reports": notifications.Daily,
	}})
	issue := func(number int, category string) notifications.Message {
		message := comment(fmt.Sprintf("Sophie commented on issue #%d", number))
		message.Category, message.URL = category, fmt.Sprintf("/issues/%d", number)

		return message
	}
	notify(t, ctx, &user, issue(43, "reports"), "mail")
	notify(t, ctx, &user, issue(42, "comments"), "mail")
	client.TravelTo(monday.Add(2 * time.Hour))
	notify(t, ctx, &user, issue(44, "comments"), "mail")
	mails := mailtest.New(client)

	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC))

	sent := mails.Sent[notifications.DigestMail]()
	if len(sent) != 1 {
		t.Fatalf("%d digests were sent, want 1", len(sent))
	}
	if sent[0].Subject != "You have 3 new notifications" || !sent[0].HasTo(user.Email) {
		t.Errorf("the digest's subject is %q to %v", sent[0].Subject, sent[0].To)
	}
	want := []string{
		"3 new notifications",
		"2 in Comments and 1 in Reports.",
		"Comments (2)",
		"Sophie commented on issue #44 (Mon 12:00 PM)",
		"Looks <great>",
		"http://localhost/issues/44",
		"Sophie commented on issue #42 (Mon 10:00 AM)",
		"Looks <great>",
		"http://localhost/issues/42",
		"Reports (1)",
		"Sophie commented on issue #43 (Mon 10:00 AM)",
		"Looks <great>",
		"http://localhost/issues/43",
		"You receive this digest because of your notification preferences at Laravel.",
	}
	if got := lines(sent[0].Text); !slices.Equal(got, want) {
		t.Errorf("the digest's text is\n%s\nwant\n%s", strings.Join(got, "\n"), strings.Join(want, "\n"))
	}
	html := sent[0].HTML
	last := 0
	for _, part := range []string{"Comments", "issues/44", "issues/42", "Reports", "issues/43"} {
		i := strings.Index(html[last:], part)
		if i < 0 {
			t.Fatalf("the digest's HTML has no %q after position %d", part, last)
		}
		last += i
	}
	if !strings.Contains(html, "Looks &lt;great&gt;") || strings.Contains(html, "<great>") {
		t.Error("the digest's HTML doesn't escape the body")
	}
	for _, missing := range []string{"View all notifications", "Manage your preferences"} {
		if strings.Contains(html, missing) {
			t.Errorf("the digest's HTML shows %q without its link", missing)
		}
	}
}

func TestTheDigestMailLinksToTheInboxAndThePreferences(t *testing.T) {
	client, user := digestClient(t, func(cfg *notifications.Config) {
		cfg.DigestInboxURL, cfg.DigestPreferencesURL = "/notifications", "/settings/notifications"
	})
	ctx := client.Context()
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Sophie commented on issue #42"), "mail")
	unsafe := comment("Sophie mentioned you")
	unsafe.URL = "javascript:alert(1)"
	notify(t, ctx, &user, unsafe, "mail")
	mails := mailtest.New(client)

	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC))

	sent := mails.Sent[notifications.DigestMail]()
	if len(sent) != 1 {
		t.Fatalf("%d digests were sent, want 1", len(sent))
	}
	want := []string{
		"2 new notifications",
		"Comments (2)",
		"Sophie mentioned you (Mon 10:00 AM)",
		"Looks <great>",
		"Sophie commented on issue #42 (Mon 10:00 AM)",
		"Looks <great>",
		"http://localhost/issues/42",
		"View all notifications: http://localhost/notifications",
		"You receive this digest because of your notification preferences at Laravel.",
		"Manage your preferences: http://localhost/settings/notifications",
	}
	if got := lines(sent[0].Text); !slices.Equal(got, want) {
		t.Errorf("the digest's text is\n%s\nwant\n%s", strings.Join(got, "\n"), strings.Join(want, "\n"))
	}
	for _, link := range []string{`href="http://localhost/notifications"`, `href="http://localhost/settings/notifications"`} {
		if !strings.Contains(sent[0].HTML, link) {
			t.Errorf("the digest's HTML has no %s", link)
		}
	}
	if strings.Contains(sent[0].HTML, "javascript:") {
		t.Error("the digest's HTML links to a javascript: URL")
	}
}

func TestTheApplicationChangesTheDigestMail(t *testing.T) {
	client, user := digestClient(t, func(cfg *notifications.Config) {
		cfg.DigestInboxURL = "/notifications"
		cfg.DigestMail = func(_ context.Context, to any, mail *notifications.DigestMail) error {
			mail.Subject = fmt.Sprintf("%s, %d things happened", to.(*User).Name, mail.Count)
			mail.InboxURL = "https://app.example.com/inbox"
			mail.PreferencesURL = "javascript:alert(1)"

			return nil
		}
	})
	ctx := client.Context()
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Hello"), "mail")
	mails := mailtest.New(client)

	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC))

	sent := mails.Sent[notifications.DigestMail]()
	if len(sent) != 1 {
		t.Fatalf("%d digests were sent, want 1", len(sent))
	}
	if sent[0].Subject != "taylor, 1 things happened" {
		t.Errorf("the subject is %q", sent[0].Subject)
	}
	if !strings.Contains(sent[0].Text, "View all notifications: https://app.example.com/inbox") ||
		strings.Contains(sent[0].Text, "Manage your preferences") {
		t.Errorf("the digest's text is\n%s", sent[0].Text)
	}
}

func TestTheDigestSendsWhatReplacedOrCollapsedIntoANotificationWithoutMail(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{
		"comments": notifications.Daily, "reports": notifications.Daily,
	}})
	collapsing := func(name string) notifications.Message {
		message := comment(":actors commented on issue #7")
		message.Group, message.Collapse, message.Actor = "issue-7", time.Hour, &notifications.Actor{Name: name}

		return message
	}
	send(t, ctx, &user, collapsing("Sophie"))
	notify(t, ctx, &user, collapsing("Maria"), "mail")
	export := func(title, category string) notifications.Message {
		message := comment(title)
		message.Key, message.Category = "export", category

		return message
	}
	send(t, ctx, &user, export("Exporting your files…", "reports"))
	notify(t, ctx, &user, export("Your files are ready", "reports"), "mail")
	mails := mailtest.New(client)

	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC))

	sent := mails.Sent[notifications.DigestMail]()
	if len(sent) != 1 {
		t.Fatalf("%d digests were sent, want 1", len(sent))
	}
	var titles []string
	for _, section := range sent[0].Mailable.Sections {
		for _, item := range section.Items {
			titles = append(titles, item.Title)
		}
	}
	if want := []string{"Maria and Sophie commented on issue #7", "Your files are ready"}; !slices.Equal(titles, want) {
		t.Errorf("the digest holds %q, want %q", titles, want)
	}
	notificationstest.AssertNothingHeldForDigest(t, ctx, &user)
}

func TestTheDigestLeavesOutWhatANotificationWithoutMailReplaced(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, notifications.PreferenceChange{Frequencies: map[string]notifications.Frequency{"reports": notifications.Daily}})
	exporting := comment("Exporting your files…")
	exporting.Key, exporting.Category = "export", "reports"
	notify(t, ctx, &user, exporting, "mail")
	// The deployments category only offers the notification center.
	ready := comment("Your files are ready")
	ready.Key, ready.Category = "export", "deployments"
	send(t, ctx, &user, ready)
	mails := mailtest.New(client)

	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC)).AssertErrorOutputContains("Sent 0 digests.")
	mails.AssertNothingSent()
	notificationstest.AssertNothingHeldForDigest(t, ctx, &user)
}

func TestTheDigestIsANotificationThatTestsAssert(t *testing.T) {
	client, user := digestClient(t)
	ctx := client.Context()
	update(t, ctx, &user, daily)
	notify(t, ctx, &user, comment("Sophie commented on issue #42"), "mail")
	sent := notificationtest.New(client)

	sendDigests(t, client, time.Date(2026, 11, 17, 13, 0, 0, 0, time.UTC))

	sent.AssertSentTo(&user, notificationstest.DigestWith[User]("Sophie commented on issue #42"))
	digests := sent.Sent[notifications.Digest[User]]()
	if len(digests) != 1 || digests[0].Notification.Channel != "mail" || digests[0].Mail == nil ||
		digests[0].Mail.Subject != "You have 1 new notification" {
		t.Errorf("the digests are %+v", digests)
	}
	if mail, ok := digests[0].Mailable[notifications.DigestMail](); !ok || mail.Count != 1 {
		t.Errorf("the digest's mail is %+v", mail)
	}
}

func TestTheDigestWithoutTheCommandFails(t *testing.T) {
	client, user := digestClient(t)
	err := notification.Send(client.Context(), notifications.Digest[User]{Channel: "mail"}, &user)
	if err == nil || !strings.Contains(err.Error(), "notifications: the inertia-notifications:send-digests command sends digests") {
		t.Errorf("sending a digest yourself gives %v", err)
	}
}

func TestThePackageSchedulesTheDigests(t *testing.T) {
	client, _ := digestClient(t)

	client.Command("schedule:list").AssertSuccessful().AssertOutputContains("inertia-notifications:send-digests")
}

func TestHiddenPreferenceCategoriesKeepTheirDeliveryChoices(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) {
		fixturePreferences(cfg)
		cfg.Preferences.Categories = append(cfg.Preferences.Categories, notifications.Category{Key: "product", OptIn: true})
	})
	client.TravelTo(fifteenth)
	ctx := client.Context()
	user, other := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	update(t, ctx, &user, notifications.PreferenceChange{
		Categories:  map[string]map[string]bool{"billing": {"inbox": false}, "product": {"mail": true}},
		Frequencies: map[string]notifications.Frequency{"billing": notifications.Daily},
	})
	invoice := notifications.Message{ID: str.UUID(), Title: "Invoice paid", Category: "billing"}
	if got := notify(t, ctx, &user, invoice, "mail"); got != notifications.DecisionHeld {
		t.Fatalf("the daily invoice got %s", got)
	}
	before := sendAt(t, ctx, &user)

	user.PreferenceCategories, other.PreferenceCategories = []string{}, []string{}
	update(t, ctx, &user, notifications.PreferenceChange{
		Categories:  map[string]map[string]bool{"billing": {"inbox": true, "mail": false}, "product": {"mail": false}},
		Frequencies: map[string]notifications.Frequency{"billing": notifications.Weekly},
		Channels:    map[string]bool{"devices": false},
	})
	update(t, ctx, &other, notifications.PreferenceChange{
		Categories: map[string]map[string]bool{"product": {"inbox": true, "mail": true}},
	})
	if after := sendAt(t, ctx, &user); after != before {
		t.Errorf("hiding the daily category rescheduled its digest from %s to %s", before, after)
	}
	prefs, err := notifications.PreferencesOf(ctx, user)
	if err != nil {
		t.Fatal(err)
	}
	if prefs.Allows("billing", "inbox") || !prefs.Allows("product", "mail") || prefs.Frequency("billing") != notifications.Daily {
		t.Errorf("reading preferences lost hidden delivery choices: billing %v, product %v, frequency %s",
			prefs.Allows("billing", "inbox"), prefs.Allows("product", "mail"), prefs.Frequency("billing"))
	}

	for _, tc := range []struct {
		user            *User
		title, category string
		inbox           bool
		decision        notifications.Decision
	}{
		{&user, "Another invoice", "billing", false, notifications.DecisionHeld},
		{&user, "A new comment", "comments", true, notifications.DecisionSend},
		{&user, "Subscribed product news", "product", false, notifications.DecisionSend},
		{&other, "Unsubscribed product news", "product", false, notifications.DecisionDisabled},
		{&user, "New sign-in", "security", true, notifications.DecisionSend},
		{&user, "Welcome", "unlisted", true, notifications.DecisionSend},
	} {
		t.Run(tc.title, func(t *testing.T) {
			message := notifications.Message{ID: str.UUID(), Title: tc.title, Category: tc.category}
			if got := notify(t, ctx, tc.user, message, "mail"); got != tc.decision {
				t.Errorf("hidden %s got %s, want %s", tc.category, got, tc.decision)
			}
			if tc.inbox {
				notificationstest.AssertInboxMessage(t, ctx, tc.user, tc.title)
			} else {
				notificationstest.AssertInboxMessageMissing(t, ctx, tc.user, tc.title)
			}
		})
	}
}
