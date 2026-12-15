package notifications

import (
	"bytes"
	"context"
	"crypto/md5"
	"encoding/json/v2"
	"errors"
	"io"
	"net/http"
	"net/url"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"
	"unicode"
	"unicode/utf8"

	"go.laravel.com/date"
	"go.laravel.com/db"
)

// PushTransport sends an encrypted push to its push service, and returns the service's answer.
// An error means the service couldn't be reached, which the push commands show with the error's
// message. Set Config.Push.Transport to replace the HTTPS client, such as in a test.
type PushTransport interface {
	Post(ctx context.Context, request PushRequest) (PushResponse, error)
}

// PushRequest is one encrypted push, ready for a push service.
type PushRequest struct {
	// Endpoint is the URL of the device's subscription at its push service.
	Endpoint *url.URL
	// Body is the payload, encrypted for the device with the aes128gcm content coding (RFC 8291).
	Body []byte
	// Authorization is the VAPID Authorization header (RFC 8292).
	Authorization string
	// TTL is how long the push service keeps the push for a device that is offline, sent as the
	// TTL header in seconds.
	TTL time.Duration
	// Topic is the Topic header, which replaces an undelivered push of the same notification.
	Topic string
}

// PushResponse is a push service's answer to a PushRequest.
type PushResponse struct {
	// Status is the HTTP status code, such as 201 for an accepted push.
	Status int
	// Reason is why the push service refused the push, or empty when it accepted it.
	Reason string
}

// httpTransport posts pushes over HTTPS, without following redirects.
type httpTransport struct {
	client *http.Client
}

func newHTTPTransport() httpTransport {
	return httpTransport{client: &http.Client{
		Timeout: 10 * time.Second,
		CheckRedirect: func(*http.Request, []*http.Request) error {
			return http.ErrUseLastResponse
		},
	}}
}

// errUnreachable is the error of a push whose service the HTTPS client couldn't reach.
var errUnreachable = errors.New("notifications: the push service could not be reached")

func (t httpTransport) Post(ctx context.Context, push PushRequest) (PushResponse, error) {
	if push.Endpoint.Scheme != "https" {
		return PushResponse{}, errUnreachable
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, push.Endpoint.String(), bytes.NewReader(push.Body))
	if err != nil {
		return PushResponse{}, errUnreachable
	}
	req.Header.Set("Content-Type", "application/octet-stream")
	req.Header.Set("Content-Encoding", "aes128gcm")
	req.Header.Set("Urgency", "normal")
	req.Header.Set("TTL", strconv.FormatInt(int64(push.TTL/time.Second), 10))
	req.Header.Set("Topic", push.Topic)
	req.Header.Set("Authorization", push.Authorization)
	res, err := t.client.Do(req)
	if err != nil {
		return PushResponse{}, errUnreachable
	}
	defer res.Body.Close()
	if res.StatusCode >= 200 && res.StatusCode < 300 {
		return PushResponse{Status: res.StatusCode}, nil
	}

	// Refusals are short JSON or text, so the reason reads at most 4 KB of them.
	body, _ := io.ReadAll(io.LimitReader(res.Body, 4096))

	return PushResponse{Status: res.StatusCode, Reason: refusal(res.StatusCode, body)}, nil
}

// refusal returns the reason in a push service's refusal: its reason or message field, or its
// text, on one line and at most 200 characters long.
func refusal(status int, body []byte) string {
	var decoded struct {
		Reason  any `json:"reason"`
		Message any `json:"message"`
		Error   struct {
			Message any `json:"message"`
		} `json:"error"`
	}
	reason := string(body)
	if json.Unmarshal(body, &decoded) == nil {
		for _, candidate := range []any{decoded.Reason, decoded.Message, decoded.Error.Message} {
			if text, ok := candidate.(string); ok {
				reason = text

				break
			}
		}
	}
	reason = strings.Join(strings.Fields(strings.ToValidUTF8(reason, "\uFFFD")), " ")
	if reason == "" {
		reason = http.StatusText(status)
	}
	if reason == "" {
		reason = "Push refused"
	}
	if utf8.RuneCountInString(reason) > 200 {
		reason = string([]rune(reason)[:200])
	}

	return reason
}

// pushPayload is the notification that a push shows, kept in the inertiaui_push_jobs table until
// it's sent.
type pushPayload struct {
	ID       string `json:"id"`
	Title    string `json:"title"`
	Body     string `json:"body,omitzero"`
	Navigate string `json:"navigate"`
	Tag      string `json:"tag"`
	Icon     string `json:"icon,omitzero"`
	Lang     string `json:"lang,omitzero"`
	// Timestamp is the time of the notification, in Unix milliseconds.
	Timestamp int64  `json:"timestamp,omitzero"`
	Context   string `json:"context,omitzero"`
}

// topic returns the push's Topic header, which RFC 8030 limits to 32 base64url characters.
func (p pushPayload) topic() string {
	sum := md5.Sum([]byte(p.ID))

	return encodeKey(sum[:])
}

// envelope encodes the payload in the Declarative Web Push format, in Laravel PHP's key order.
func (p pushPayload) envelope(title, body string) ([]byte, error) {
	optional := func(key, value string) ordered {
		if value == "" {
			return nil
		}

		return ordered{{key, value}}
	}
	notification := ordered{{"title", title}}
	notification = append(notification, optional("body", body)...)
	notification = append(notification, field{"navigate", p.Navigate}, field{"tag", p.Tag})
	notification = append(notification, optional("icon", p.Icon)...)
	notification = append(notification, field{"silent", false})
	notification = append(notification, optional("lang", p.Lang)...)
	notification = append(notification, field{"dir", "auto"})
	if p.Timestamp != 0 {
		notification = append(notification, field{"timestamp", p.Timestamp})
	}
	data := append(ordered{{"id", p.ID}}, optional("context", p.Context)...)
	notification = append(notification, field{"data", data})

	return marshal(ordered{{"web_push", 8030}, {"notification", notification}, {"mutable", true}})
}

// json encodes the payload, shortening the body and then the title to fit in maxPushPayload.
func (p pushPayload) json() ([]byte, error) {
	title, body := strings.ToValidUTF8(p.Title, "\uFFFD"), strings.ToValidUTF8(p.Body, "\uFFFD")
	for {
		encoded, err := p.envelope(title, body)
		if err != nil || len(encoded) <= maxPushPayload {
			return encoded, err
		}
		overflow := len(encoded) - maxPushPayload
		switch {
		case body != "":
			body = shorten(body, overflow)
		case title != "":
			title = shorten(title, overflow)
		default:
			return nil, errors.New("notifications: the push does not fit in one encrypted record, even without its title")
		}
	}
}

// shorten cuts at least overflow bytes from text at a character boundary, and ends it with an
// ellipsis. Nothing left gives an empty string.
func shorten(text string, overflow int) string {
	limit := max(0, len(text)-overflow-len("…"))
	for limit > 0 && !utf8.RuneStart(text[limit]) {
		limit--
	}
	kept := strings.TrimRightFunc(text[:limit], unicode.IsSpace)
	if kept == "" {
		return ""
	}

	return kept + "…"
}

// pushResult is the outcome of a push to one device.
type pushResult struct {
	device int64
	// status is the HTTP status the push service answered with, or 0 when nothing was sent.
	status int
	// reason is the reason the push service gave, or why nothing was sent.
	reason string
	// removed reports whether the device was removed, as its subscription expired or its push
	// service answered 404 or 410.
	removed bool
}

func (r pushResult) delivered() bool {
	return r.status >= 200 && r.status < 300
}

// deviceKeys is a subscribed device with the keys that encrypt its pushes.
type deviceKeys struct {
	ID        int64  `db:"id"`
	Revision  int64  `db:"revision"`
	Endpoint  string `db:"endpoint"`
	P256dh    []byte `db:"p256dh"`
	Auth      []byte `db:"auth"`
	ExpiresAt *int64 `db:"expires_at"`
	VapidKey  string `db:"vapid_key"`
}

// send sends the payload to every device of the owner, and returns each push service's answer.
// While a test records pushes, it records the payload of each device that would receive it.
func (p *pusher) send(ctx context.Context, owner string, payload pushPayload) ([]pushResult, error) {
	devices, err := db.Table("inertiaui_push_devices").
		Select("id", "revision", "endpoint", "p256dh", "auth", "expires_at", "vapid_key").
		WhereEq("owner", owner).OrderBy("id").Get[deviceKeys](tables(ctx))
	if err != nil || len(devices) == 0 {
		return nil, err
	}
	encoded, err := payload.json()
	if err != nil {
		return nil, err
	}
	now := date.Now(ctx)
	expired := func(device deviceKeys) bool { return device.ExpiresAt != nil && *device.ExpiresAt < now.UnixMilli() }
	results := make([]pushResult, len(devices))
	requests := make([]*PushRequest, len(devices))
	for i, device := range devices {
		results[i].device = device.ID
		endpoint, listed := p.endpoint(device.Endpoint)
		switch {
		case expired(device):
			results[i].reason = "The subscription expired."
		case !listed:
			results[i].reason = "The push service is no longer listed in the push configuration."
		case device.VapidKey != p.vapid.publicKey:
			results[i].reason = "The browser subscribed with another VAPID public key."
		case p.recorded.Recording():
			p.recorded.Add(owner, device.ID, encoded)
			results[i].status = http.StatusCreated
		default:
			body, err := encrypt(encoded, device.P256dh, device.Auth)
			if err != nil {
				return nil, err
			}
			authorization, err := p.vapid.authorization(endpoint, now.Add(12*time.Hour).Unix())
			if err != nil {
				return nil, err
			}
			requests[i] = &PushRequest{Endpoint: endpoint, Body: body, Authorization: authorization, TTL: p.config.TTL, Topic: payload.topic()}
		}
	}
	var sending sync.WaitGroup
	for i, request := range requests {
		if request == nil {
			continue
		}
		sending.Go(func() {
			response, err := p.transport.Post(ctx, *request)
			if err != nil {
				results[i].reason = "The push service could not be reached"
				if !errors.Is(err, errUnreachable) {
					results[i].reason += ": " + err.Error()
				}

				return
			}
			results[i].status, results[i].reason = response.Status, response.Reason
		})
	}
	sending.Wait()

	for i, device := range devices {
		if !expired(device) && results[i].status != http.StatusNotFound && results[i].status != http.StatusGone {
			continue
		}
		// The browser may have saved this endpoint again while its push service answered, which
		// changed its revision, so only the subscription that was sent to is removed.
		removed, err := writeValue(ctx, func(ctx context.Context) (int64, error) {
			return db.Table("inertiaui_push_devices").WhereEq("id", device.ID).WhereEq("owner", owner).
				WhereEq("revision", device.Revision).Delete(ctx)
		})
		if err != nil {
			return nil, err
		}
		results[i].removed = removed > 0
	}

	return results, nil
}

// queuePush queues the push of a stored delivery when its message asks for one, push is on, the
// notification alerts the recipient, and the recipient receives its category on the push
// channel. A replayed delivery queues the push that a failed earlier attempt didn't, and never
// one that was already queued.
func (c *center) queuePush(ctx context.Context, to recipient, id string, prefs storedPreferences, s scope, it item) error {
	if c.push == nil || !it.message.Push {
		return nil
	}
	stored, err := pushTarget(ctx, to.owner(), id)
	if err != nil || stored == nil || !stored.message.Push || stored.quiet || stored.throttled ||
		stored.state.read != nil || stored.state.archived != nil {
		return err
	}
	// A keyed notification that a later delivery replaced, and a collapsed one that a later
	// delivery joined, push only for their latest delivery.
	if ids := stored.history.IDs; (stored.keyed || stored.collapsed) && len(ids) > 0 && ids[len(ids)-1] != id {
		return nil
	}
	if !prefs.allows(c.config.Preferences, stored.category, "push") {
		return nil
	}

	payload := c.push.payload(it.serialize(s, nil))
	delay, _ := stored.message.readDelay("push")
	queued, err := c.push.enqueue(ctx, to.owner(), id, payload, delay)
	if err != nil || !queued || !c.push.recorded.Recording() {
		return err
	}
	// While a test records pushes, they go out right away, also those that wait for a read.
	_, err = c.push.deliverDue(ctx, 100)

	return err
}

// pushTarget returns the row that holds a delivery, as lookup finds it, or nil.
func pushTarget(ctx context.Context, owner, deliveryID string) (*item, error) {
	rows, err := visibleItems(plainScope(owner), now(ctx), true).
		Join("iun_delivery_ids as d", "d.item", "=", "visible.pk").Select("visible.*").
		WhereEq("d.owner", owner).WhereEq("d.delivery", deliveryID).Limit(1).Get[itemRow](tables(ctx))
	if err != nil || len(rows) == 0 {
		return nil, err
	}
	it, err := rows[0].item()

	return &it, err
}

// payload returns the push of a stored notification, translated as the recipient reads it.
func (p *pusher) payload(serialized ordered) pushPayload {
	value := func(key string) string {
		i := slices.IndexFunc(serialized, func(f field) bool { return f.key == key })
		if i < 0 {
			return ""
		}
		text, _ := serialized[i].value.(string)

		return text
	}
	id := value("id")
	payload := pushPayload{
		ID: id, Title: value("title"), Body: value("body"), Tag: "inertiaui-inbox-" + id,
		Navigate: p.origin + p.prefix + "/" + url.PathEscape(id) + "/open",
		Icon:     p.config.Icon, Context: value("context"),
	}
	for _, f := range serialized {
		actor, ok := f.value.(ordered)
		if f.key != "actor" || !ok {
			continue
		}
		for _, detail := range actor {
			if avatar, ok := detail.value.(string); ok && detail.key == "avatar" && absoluteURL(avatar) {
				payload.Icon = avatar
			}
		}
	}
	if created, err := time.Parse(time.RFC3339, value("createdAt")); err == nil {
		payload.Timestamp = created.UnixMilli()
	}

	return payload
}

// absoluteURL reports whether value is an http or https URL with a host.
func absoluteURL(value string) bool {
	u, err := url.Parse(value)

	return err == nil && (u.Scheme == "http" || u.Scheme == "https") && u.Host != ""
}

// enqueue queues the push of a stored delivery, due after delay, and reports whether it will be
// sent. A delivery whose push is queued or sent, or whose notification no longer alerts, or whose
// recipient has no devices, keeps a job without a payload as its receipt, so a replay of the
// delivery never queues the push again.
func (p *pusher) enqueue(ctx context.Context, owner, deliveryID string, payload pushPayload, delay time.Duration) (bool, error) {
	encoded, err := json.Marshal(payload)
	if err != nil {
		return false, err
	}
	due := date.Now(ctx).Add(delay).Unix()
	if p.recorded.Recording() {
		due = date.Now(ctx).Unix()
	}

	return writeValue(ctx, func(ctx context.Context) (bool, error) {
		delivered, err := db.Table("iun_delivery_ids").WhereEq("owner", owner).WhereEq("delivery", deliveryID).Exists(ctx)
		if err != nil || !delivered {
			return false, err
		}
		queued, err := db.Table("inertiaui_push_jobs").WhereEq("owner", owner).WhereEq("delivery_id", deliveryID).Exists(ctx)
		if err != nil || queued {
			return false, err
		}
		devices, err := db.Table("inertiaui_push_devices").WhereEq("owner", owner).Exists(ctx)
		if err != nil {
			return false, err
		}
		var stored any
		if devices {
			stored = string(encoded)
		}

		return devices, db.Table("inertiaui_push_jobs").Insert(ctx, db.Values{
			"owner": owner, "delivery_id": deliveryID, "payload": stored, "due_at": due,
		})
	})
}

// pushJob is a queued push that a run of inertia-notifications:send-pushes claimed.
type pushJob struct {
	ID         int64  `db:"id"`
	Owner      string `db:"owner"`
	DeliveryID string `db:"delivery_id"`
	Payload    string `db:"payload"`
	Attempts   int64  `db:"attempts"`
}

// pushLease is how long a run of inertia-notifications:send-pushes holds a queued push before
// another run may send it, such as after the first one stopped halfway.
const pushLease = 2 * time.Minute

// deliverDue sends up to limit queued pushes that are due. Each push is leased before it's sent,
// so two runs never send it twice, and a push whose run stopped before it finished is sent again
// once its lease ends. A push whose notification the recipient read, archived or deleted, that a
// later delivery replaced, or whose user was deleted, is dropped.
func (p *pusher) deliverDue(ctx context.Context, limit int) ([]pushResult, error) {
	var results []pushResult
	for range limit {
		at := date.Now(ctx).Unix()
		job, err := writeValue(ctx, func(ctx context.Context) (*pushJob, error) {
			jobs, err := db.Table("inertiaui_push_jobs").Select("id", "owner", "delivery_id", "payload", "attempts").
				WhereNotNull("payload").WhereLe("due_at", at).WhereLe("lease_until", at).
				OrderBy("due_at").OrderBy("id").Limit(1).Get[pushJob](ctx)
			if err != nil || len(jobs) == 0 {
				return nil, err
			}
			job := jobs[0]
			job.Attempts++
			_, err = db.Table("inertiaui_push_jobs").WhereEq("id", job.ID).Update(ctx, db.Values{
				"lease_until": at + int64(pushLease/time.Second), "attempts": job.Attempts,
			})

			return &job, err
		})
		if err != nil || job == nil {
			return results, err
		}

		stored, err := lookup(ctx, job.Owner, job.DeliveryID)
		if err != nil {
			return results, err
		}
		deliver := stored != nil && !stored.read && !stored.archived && !stored.superseded
		if deliver {
			// A user who was deleted while the push waited receives it no longer.
			if deliver, err = p.exists(ctx, job.Owner); err != nil {
				return results, err
			}
		}
		if deliver {
			var payload pushPayload
			if err := json.Unmarshal([]byte(job.Payload), &payload); err != nil {
				return results, err
			}
			sent, err := p.send(ctx, job.Owner, payload)
			if err != nil {
				return results, err
			}
			results = append(results, sent...)
		}

		// The job stays as the delivery's receipt. A run whose lease ended, and whose push another
		// run sent again, leaves it alone.
		err = write(ctx, func(ctx context.Context) error {
			_, err := db.Table("inertiaui_push_jobs").WhereEq("id", job.ID).WhereEq("attempts", job.Attempts).
				Update(ctx, db.Values{"payload": nil, "lease_until": 0})

			return err
		})
		if err != nil {
			return results, err
		}
	}

	return results, nil
}
