package notifications

import (
	"cmp"
	"context"
	"encoding/json/v2"
	"errors"
	"fmt"
	"net/url"
	"slices"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/console"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/str"
	"go.laravel.com/urls"
)

// sendDigestsCommand sends the digests whose time has come, one per user and channel. The
// package schedules it every minute, since each user receives their digests at the time in their
// own timezone.
type sendDigestsCommand struct{}

func (*sendDigestsCommand) Name() string { return "inertia-notifications:send-digests" }

func (*sendDigestsCommand) Description() string {
	return "Send the notification digests whose time has come"
}

func (*sendDigestsCommand) Run(ctx context.Context, out *console.Console) error {
	sent, failures, err := centerOf(ctx).sendDue(ctx, date.Now(ctx))
	if err != nil {
		return err
	}
	// A digest that fails keeps its notifications for the next run, and the other digests still
	// go out on this one.
	for _, failure := range failures {
		laravel.Report(ctx, failure)
	}
	out.Infof("Sent %d digests.", sent)
	if len(failures) > 0 {
		out.Warnf("%d digests failed and wait for the next run.", len(failures))
	}

	return nil
}

// heldRow is a held channel of a notification, as the digest reads it.
type heldRow struct {
	NotificationID string `db:"notification_id"`
	Kind           string `db:"kind"`
	Category       string `db:"category"`
	Channel        string `db:"channel"`
	Data           string `db:"data"`
	UnlessRead     bool   `db:"unless_read"`
	InInbox        bool   `db:"in_inbox"`
	SendAt         int64  `db:"send_at"`
	CreatedAt      int64  `db:"created_at"`
}

var heldColumns = []string{
	"notification_id", "kind", "category", "channel", "data", "unless_read", "in_inbox", "send_at", "created_at",
}

// errLostClaim is the failure of a run whose lease another run took over, after the run stopped
// renewing it.
var errLostClaim = errors.New("notifications: the digest run lost its claim on the batch")

// databaseClock returns the clock of the database of the notification tables in Unix
// milliseconds. Leases expire by it, so a run whose clock is ahead can't take over another run's
// batch.
func databaseClock(ctx context.Context) db.Expr {
	switch db.From(tables(ctx)).Dialect() {
	case db.SQLite:
		return db.Raw("cast(unixepoch('subsec') * 1000 as integer)")
	case db.Postgres:
		return db.Raw("cast(floor(extract(epoch from clock_timestamp()) * 1000) as bigint)")
	default:
		return db.Raw("cast(floor(unix_timestamp(now(3)) * 1000) as signed)")
	}
}

// unleased limits a query to the rows that no run holds a lease on.
func unleased(q *db.Query, clock db.Expr) *db.Query {
	return q.WhereGroup(func(q *db.Query) *db.Query { return orNull(q.WhereLe("lease_until", clock), "lease_until") })
}

// sendDue sends the digests whose time came at at, one per user and channel, and returns how
// many users received one, and the failures of the digests that wait for the next run.
func (c *center) sendDue(ctx context.Context, at time.Time) (int, []error, error) {
	type group struct {
		Owner   string `db:"owner"`
		Channel string `db:"channel"`
	}
	groups, err := unleased(db.Table(digestTable).Select("owner", "channel").Distinct().
		WhereLe("send_at", at.UnixMilli()), databaseClock(ctx)).
		OrderBy("owner").OrderBy("channel").Get[group](tables(ctx))
	if err != nil {
		return 0, nil, err
	}
	sent := map[string]bool{}
	var failures []error
	for _, g := range groups {
		delivered, err := c.sendDigestOf(ctx, g.Owner, g.Channel, at)
		if err != nil {
			failures = append(failures, fmt.Errorf("notifications: sending the %s digest of %s: %w", g.Channel, g.Owner, err))

			continue
		}
		if delivered {
			sent[g.Owner] = true
		}
	}

	return len(sent), failures, nil
}

// sendDigestOf sends an owner's due notifications that a channel held, and reports whether it
// sent a digest. The notifications are forgotten once the digest is sent, or when none of them
// should be sent anymore. A digest that fails keeps them.
func (c *center) sendDigestOf(ctx context.Context, owner, channel string, at time.Time) (bool, error) {
	to, err := recipientFromOwner(owner)
	if err != nil {
		return false, err
	}
	userCtx, user, err := c.userOf(ctx, to)
	if db.IsNotFound(err) {
		// The user was deleted, so their held notifications are forgotten.
		return false, write(ctx, func(ctx context.Context) error {
			_, err := db.Table(digestTable).WhereEq("owner", owner).Delete(ctx)

			return err
		})
	}
	if err != nil {
		return false, err
	}

	token := str.UUID()
	prefs, rows, err := c.claim(ctx, owner, channel, token, at)
	if err != nil || len(rows) == 0 {
		return false, err
	}
	sent, err := c.withLease(userCtx, token, func(ctx context.Context) (bool, error) {
		return c.deliverDigest(ctx, user, owner, channel, prefs, rows, at)
	})
	claimed := db.Table(digestTable).WhereEq("lease", token)
	if err != nil {
		_, release := claimed.Update(tables(ctx), db.Values{"lease": nil, "lease_until": nil})

		return false, errors.Join(err, release)
	}
	_, err = claimed.Delete(tables(ctx))

	return sent, err
}

// claim leases an owner's due notifications that a channel held to this run, and returns them,
// newest first, with the owner's preferences. It claims nothing while another run holds a lease on
// the owner's notifications of the channel, and while the owner is paused or outside their
// notification hours, which moves the due notifications to when notifications reach them again.
func (c *center) claim(ctx context.Context, owner, channel, token string, at time.Time) (storedPreferences, []heldRow, error) {
	type claimed struct {
		prefs storedPreferences
		rows  []heldRow
	}
	result, err := writeValue(ctx, func(ctx context.Context) (claimed, error) {
		prefs, err := c.preferencesOf(ctx, owner)
		if err != nil {
			return claimed{}, err
		}
		clock := databaseClock(ctx)
		batch := func() *db.Query {
			return db.Table(digestTable).WhereEq("owner", owner).WhereEq("channel", channel)
		}
		if next := prefs.deliveryTime(c.config.Preferences, at); next.After(at) {
			_, err := unleased(batch().WhereLe("send_at", at.UnixMilli()), clock).
				Update(ctx, db.Values{"send_at": next.UnixMilli()})

			return claimed{}, err
		}
		if taken, err := batch().WhereGt("lease_until", clock).Exists(ctx); err != nil || taken {
			return claimed{}, err
		}
		_, err = batch().WhereLe("send_at", at.UnixMilli()).Update(ctx, db.Values{
			"lease": token, "lease_until": db.Raw("? + ?", clock, c.digestLease.Milliseconds()),
		})
		if err != nil {
			return claimed{}, err
		}
		rows, err := db.Table(digestTable).Select(heldColumns...).WhereEq("lease", token).
			OrderByDesc("created_at").OrderByDesc("id").Get[heldRow](ctx)

		return claimed{prefs: prefs, rows: rows}, err
	})

	return result.prefs, result.rows, err
}

// withLease runs fn while it renews the lease of the batch it claimed under token, so another run
// can't take over the batch while fn sends it, however long that takes. A run that stops lets its
// lease expire after digestLease. fn's context ends when the run loses its claim.
func (c *center) withLease(ctx context.Context, token string, fn func(ctx context.Context) (bool, error)) (bool, error) {
	ctx, cancel := context.WithCancelCause(ctx)
	defer cancel(nil)
	done, stopped := make(chan struct{}), make(chan struct{})
	go func() {
		defer close(stopped)
		ticker := time.NewTicker(max(c.digestLease/3, time.Millisecond))
		defer ticker.Stop()
		for {
			select {
			case <-done:
				return
			case <-ticker.C:
				renewed, err := db.Table(digestTable).WhereEq("lease", token).Update(tables(ctx), db.Values{
					"lease_until": db.Raw("? + ?", databaseClock(ctx), c.digestLease.Milliseconds()),
				})
				if err == nil && renewed == 0 {
					err = errLostClaim
				}
				if err != nil {
					cancel(err)

					return
				}
			}
		}
	}()
	sent, err := fn(ctx)
	close(done)
	<-stopped
	if cause := context.Cause(ctx); err != nil && cause != nil {
		err = cause
	}

	return sent, err
}

// deliverDigest sends the digest of the claimed rows, newest first, and reports whether it sent
// one. It leaves out the notifications the user should no longer receive: of a category they
// turned off on the channel since, retracted ones, ones that a later notification with their key
// replaced, and ones that waited for a read once they're read. The notifications that collapsed
// into one row show once, as the newest of them, with the row's message.
func (c *center) deliverDigest(ctx context.Context, user any, owner, channel string, prefs storedPreferences, rows []heldRow, at time.Time) (bool, error) {
	cfg := c.config.Preferences
	to, err := c.recipientOf(user)
	if err != nil {
		return false, err
	}
	s := c.scopeWith(ctx, to, prefs)
	shown := map[string]bool{}
	var items []DigestItem
	for _, row := range rows {
		if !prefs.allows(cfg, row.Category, channel) {
			continue
		}
		current, err := lookup(ctx, owner, row.NotificationID)
		if err != nil {
			return false, err
		}
		if current == nil && row.InInbox || current != nil && (current.superseded || current.read && row.UnlessRead) {
			continue
		}
		it := item{id: row.NotificationID, kind: row.Kind, category: row.Category}
		if current != nil {
			it = current.item
		} else if err := json.Unmarshal([]byte(row.Data), &it.message); err != nil {
			return false, fmt.Errorf("notifications: the held notification %s doesn't decode: %w", row.NotificationID, err)
		}
		if shown[it.id] {
			continue
		}
		shown[it.id] = true
		items = append(items, c.digestItem(ctx, s, it, row, channel, prefs.timezone(cfg), at))
	}
	if len(items) == 0 {
		return false, nil
	}
	slices.Reverse(items)

	var message any
	if channel == "mail" {
		mail := c.digestMail(ctx, items)
		if c.config.DigestMail != nil {
			if err := c.config.DigestMail(ctx, user, &mail); err != nil {
				return false, err
			}
		}
		mail.InboxURL, mail.PreferencesURL = digestLink(ctx, mail.InboxURL), digestLink(ctx, mail.PreferencesURL)
		message = mail
	} else {
		if c.config.DigestMessage == nil {
			return false, fmt.Errorf("notifications: digests hold the %s channel, so Config.DigestMessage must return its message", channel)
		}
		if message, err = c.config.DigestMessage(ctx, user, channel, items); err != nil {
			return false, err
		}
	}

	return true, c.sendDigest(ctx, user, channel, items, message)
}

// digestItem returns a held notification as the digest shows it.
func (c *center) digestItem(ctx context.Context, s scope, it item, row heldRow, channel string, zone *time.Location, at time.Time) DigestItem {
	serialized := it.serialize(s, nil)
	text := func(key string) string {
		for _, f := range serialized {
			if f.key == key {
				value, _ := f.value.(string)

				return value
			}
		}

		return ""
	}
	var actor Actor
	if it.message.Actor != nil {
		actor = *it.message.Actor
	}
	created := time.UnixMilli(row.CreatedAt)

	return DigestItem{
		ID:        row.NotificationID,
		Type:      row.Kind,
		Category:  row.Category,
		Channel:   channel,
		Message:   it.message,
		Title:     text("title"),
		Body:      text("body"),
		URL:       digestLink(ctx, it.message.URL),
		Image:     digestLink(ctx, it.message.Image),
		Avatar:    digestLink(ctx, actor.Avatar),
		Initials:  initials(actor.Name),
		Time:      digestTime(created.In(zone), at.In(zone)),
		CreatedAt: created,
	}
}

// digestMail returns the mail of a digest's items, translated.
func (c *center) digestMail(ctx context.Context, items []DigestItem) DigestMail {
	subject, heading := "You have :count new notifications", ":count new notifications"
	if len(items) == 1 {
		subject, heading = "You have :count new notification", ":count new notification"
	}
	count := map[string]any{"count": len(items)}

	// Categories follow the configured order, with the newest notifications first in each.
	var sections []DigestSection
	for _, it := range slices.Backward(items) {
		i := slices.IndexFunc(sections, func(s DigestSection) bool { return s.Category == it.Category })
		if i < 0 {
			listed, _ := c.config.Preferences.category(it.Category)
			sections = append(sections, DigestSection{
				Category: it.Category, Label: c.translateText(ctx, cmp.Or(listed.Label, it.Category)),
			})
			i = len(sections) - 1
		}
		sections[i].Items = append(sections[i].Items, it)
	}
	order := func(s DigestSection) int {
		i := slices.IndexFunc(c.config.Preferences.Categories, func(c Category) bool { return c.Key == s.Category })

		return cmp.Or(i+1, len(c.config.Preferences.Categories)+1)
	}
	slices.SortStableFunc(sections, func(a, b DigestSection) int { return cmp.Compare(order(a), order(b)) })

	lead := ""
	if len(sections) > 1 {
		counts := make([]string, 0, len(sections))
		for _, section := range sections {
			counts = append(counts, c.translate(ctx, ":count in :category", map[string]any{
				"count": len(section.Items), "category": section.Label,
			}))
		}
		last := len(counts) - 1
		lead = strings.Join(counts[:last], ", ") + " " + c.translateText(ctx, "and") + " " + counts[last] + "."
	}

	return DigestMail{
		Count:            len(items),
		Subject:          c.translate(ctx, subject, count),
		Heading:          c.translate(ctx, heading, count),
		Lead:             lead,
		Sections:         sections,
		InboxURL:         c.config.DigestInboxURL,
		InboxLabel:       c.translateText(ctx, "View all notifications"),
		PreferencesURL:   c.config.DigestPreferencesURL,
		PreferencesLabel: c.translateText(ctx, "Manage your preferences"),
		Footer: c.translate(ctx, "You receive this digest because of your notification preferences at :app.",
			map[string]any{"app": config.From(ctx).App.Name}),
		View:     DigestView,
		TextView: DigestView,
	}
}

// digestLink returns a path or URL as an absolute URL of the application, or empty for none, or
// for one that isn't http or https with a host, such as a javascript: URL.
func digestLink(ctx context.Context, path string) string {
	if strings.TrimSpace(path) == "" {
		return ""
	}
	absolute := urls.To(ctx, path)
	link, err := url.Parse(absolute)
	if err != nil || link.Scheme != "http" && link.Scheme != "https" || link.Host == "" {
		return ""
	}

	return absolute
}

// digestTime formats when a notification was held as the mail shows it: the time of day for
// today, the weekday and time within the past week, and the date before.
func digestTime(created, now time.Time) string {
	day := func(t time.Time) time.Time { return time.Date(t.Year(), t.Month(), t.Day(), 0, 0, 0, 0, time.UTC) }
	switch days := day(now).Sub(day(created)) / (24 * time.Hour); {
	case days <= 0:
		return created.Format("3:04 PM")
	case days <= 6:
		return created.Format("Mon 3:04 PM")
	default:
		return created.Format("Jan 2, 2006")
	}
}

// initials returns the uppercased first letters of the first two words of a name, as the
// notification center shows an actor without an avatar.
func initials(name string) string {
	words := strings.Fields(name)
	var out strings.Builder
	for _, word := range words[:min(len(words), 2)] {
		r, _ := utf8.DecodeRuneInString(word)
		out.WriteRune(unicode.ToUpper(r))
	}

	return out.String()
}

// held returns the notifications held for a user, oldest first, as the frontend receives them,
// with the time their digest goes out in "sendAt" and the channels that hold them in "channels".
func (c *center) held(ctx context.Context, user any) ([]map[string]any, error) {
	to, err := c.recipientOf(user)
	if err != nil {
		return nil, err
	}
	s, err := c.scopeOf(ctx, to)
	if err != nil {
		return nil, err
	}
	rows, err := db.Table(digestTable).Select(heldColumns...).WhereEq("owner", to.owner()).
		OrderBy("created_at").OrderBy("id").Get[heldRow](tables(ctx))
	if err != nil {
		return nil, err
	}
	var list []ordered
	index := map[string]int{}
	for _, row := range rows {
		if i, ok := index[row.NotificationID]; ok {
			channels := list[i][len(list[i])-1]
			list[i][len(list[i])-1] = field{"channels", append(channels.value.([]string), row.Channel)}

			continue
		}
		it := item{id: row.NotificationID, kind: row.Kind, category: row.Category, created: row.CreatedAt / 1000}
		if err := json.Unmarshal([]byte(row.Data), &it.message); err != nil {
			return nil, err
		}
		index[row.NotificationID] = len(list)
		list = append(list, append(it.serialize(s, nil),
			field{"sendAt", iso(time.UnixMilli(row.SendAt))}, field{"channels", []string{row.Channel}}))
	}
	encoded, err := marshal(list)
	if err != nil {
		return nil, err
	}
	var decoded []map[string]any

	return decoded, json.Unmarshal(encoded, &decoded)
}
