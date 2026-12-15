package notifications

import (
	"context"
	"crypto/sha256"
	_ "embed"
	"encoding/hex"
	"fmt"
	"mime"
	"net/http"
	"net/url"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/cookie"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/routing"
	"go.laravel.com/schedule"
	"go.laravel.com/session"
	"go.laravel.com/str"
	"go.laravel.com/web"

	"github.com/inertiaui/notifications/go/internal/recording"
)

// PushDeviceCookie is the cookie that tells the current browser's push subscription apart. It
// holds the hash of the subscription's endpoint, which the web middleware group encrypts.
const PushDeviceCookie = "inertiaui_push_device"

// workerScript is the service worker that shows the pushes, the same file that Laravel PHP and
// Laravel Rust serve.
//
//go:embed worker.js
var workerScript []byte

// maxPushDevices is the most devices a recipient keeps. Subscribing another removes the device
// that was active the longest ago.
const maxPushDevices = 20

// PushConfig sends the notifications of the inbox channel whose Message asks for it to the
// devices of their recipients with Web Push. Register reads PublicKey, PrivateKey and Subject
// from VAPID_PUBLIC_KEY, VAPID_PRIVATE_KEY and VAPID_SUBJECT, before the configure functions run.
// The pushes link to the application's APP_URL.
type PushConfig struct {
	// Enabled sends pushes, and adds the Push column and the device control to the preferences.
	// It needs the VAPID keys and subject. Defaults to false.
	Enabled bool
	// PublicKey is the VAPID public key that browsers subscribe with, as unpadded base64url, which
	// the inertia-notifications:vapid command generates.
	PublicKey string
	// PrivateKey is the VAPID private key that signs each push, as unpadded base64url.
	PrivateKey string
	// Subject is the mailto: address or https:// URL where push services may reach you, on a
	// domain you own.
	Subject string
	// Hosts are the push services that browsers may subscribe with. A "*." prefix matches any
	// subdomain. Defaults to the services of Chrome, Firefox, Safari and Edge.
	Hosts []string
	// TTL is how long a push service keeps a push for a device that is offline, in whole seconds.
	// Defaults to a day.
	TTL time.Duration
	// Icon is the absolute URL of the image of a push whose actor has no avatar URL.
	Icon string
	// Transport sends the encrypted pushes to their push services. Nil sends them over HTTPS.
	Transport PushTransport
}

// defaultPush returns the defaults of the push settings, which match Laravel PHP's.
func defaultPush() PushConfig {
	return PushConfig{
		Hosts: []string{"fcm.googleapis.com", "*.push.services.mozilla.com", "*.push.apple.com", "*.notify.windows.com"},
		TTL:   24 * time.Hour,
	}
}

// pushFromEnv reads the VAPID keys and subject from the environment, as Laravel PHP's config does.
func pushFromEnv(cfg *Config, env *config.Env) {
	cfg.Push.PublicKey = env.String("VAPID_PUBLIC_KEY", cfg.Push.PublicKey)
	cfg.Push.PrivateKey = env.String("VAPID_PRIVATE_KEY", cfg.Push.PrivateKey)
	cfg.Push.Subject = env.String("VAPID_SUBJECT", cfg.Push.Subject)
}

// pushForTests gives push a new key pair and a subject in the testing environment when it's
// enabled without keys, as Laravel PHP's push fake does, so tests need no VAPID keys.
func pushForTests(cfg *Config, app *config.Config) error {
	if !cfg.Push.Enabled || app.App.Env != config.Testing || cfg.Push.PublicKey != "" || cfg.Push.PrivateKey != "" {
		return nil
	}
	var err error
	if cfg.Push.PublicKey, cfg.Push.PrivateKey, err = generateVAPIDKeys(); err != nil {
		return err
	}
	if cfg.Push.Subject == "" {
		cfg.Push.Subject = "mailto:tests@inertiaui.com"
	}

	return nil
}

// validate reports the first invalid push setting while push is enabled.
func (p PushConfig) validate() error {
	if !p.Enabled {
		return nil
	}
	if _, err := newVapid(p.PublicKey, p.PrivateKey, p.Subject); err != nil {
		return err
	}
	if p.TTL < 0 || p.TTL%time.Second != 0 {
		return fmt.Errorf("notifications: the push TTL must be zero or more whole seconds, %s given", p.TTL)
	}
	if p.Icon != "" && !absoluteURL(p.Icon) {
		return fmt.Errorf("notifications: the push Icon %q isn't an absolute http or https URL", p.Icon)
	}

	return nil
}

// pusher sends the pushes of one application.
type pusher struct {
	config    PushConfig
	vapid     *vapid
	transport PushTransport
	recorded  *recording.Pushes
	// origin is the scheme and host of APP_URL, which pushes link to.
	origin string
	// prefix is the URL path of the notification center's routes, without a trailing slash.
	prefix string
	// exists reports whether the user of an owner key still exists.
	exists func(ctx context.Context, owner string) (bool, error)
}

// registerPush installs Web Push in the application: its commands always, and, once it's enabled,
// its push channel in the preferences, its schedule and the middleware that keeps the device cookie
// in step with the signed-in user.
func (c *center) registerPush(app *laravel.Registrar) error {
	recorded := &recording.Pushes{Enabled: c.config.Push.Enabled, Owner: func(user any) (string, error) {
		to, err := c.recipientOf(user)

		return to.owner(), err
	}}
	app.Services(recorded)
	app.Commands(&vapidCommand{}, &checkPushCommand{}, &testPushCommand{}, &sendPushesCommand{})
	if !c.config.Push.Enabled {
		return nil
	}

	key, _ := newVapid(c.config.Push.PublicKey, c.config.Push.PrivateKey, c.config.Push.Subject)
	appURL, err := url.Parse(app.Config().App.URL)
	if err != nil || appURL.Scheme != "http" && appURL.Scheme != "https" || appURL.Host == "" {
		return fmt.Errorf("notifications: pushes link to APP_URL, which must be an http or https URL, not %q", app.Config().App.URL)
	}
	c.push = &pusher{
		config: c.config.Push, vapid: key, transport: c.config.Push.Transport, recorded: recorded,
		origin: originOf(appURL), prefix: strings.TrimRight(c.config.Prefix, "/"),
		exists: func(ctx context.Context, owner string) (bool, error) {
			to, err := recipientFromOwner(owner)
			if err != nil {
				return false, err
			}
			_, _, err = c.userOf(ctx, to)
			if db.IsNotFound(err) {
				return false, nil
			}

			return err == nil, err
		},
	}
	if c.push.transport == nil {
		c.push.transport = newHTTPTransport()
	}
	recorded.Subscribe = func(ctx context.Context, user any) (int64, error) {
		to, err := c.recipientOf(user)
		if err != nil {
			return 0, err
		}
		endpoint := "https://fcm.googleapis.com/fcm/send/" + str.UUID()
		// The browser keys of the RFC 8291 example.
		hash, err := c.push.subscribe(ctx, to.owner(), "", subscription{
			Endpoint: &endpoint,
			Keys: &subscriptionKeys{
				P256dh: new("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"),
				Auth:   new("BTBZMqHH6r4Tts7J_aSIgg"),
			},
		}, "")
		if err != nil {
			return 0, err
		}

		return db.Table("inertiaui_push_devices").WhereEq("endpoint_hash", hash).Value[int64](tables(ctx), "id")
	}

	// While push is on and no preference channel covers it, users choose their pushes in a Push
	// column, as on Laravel PHP and Laravel Rust.
	if _, covered := c.config.Preferences.channelFor("push"); !covered {
		if _, taken := c.config.Preferences.channel("push"); !taken {
			c.config.Preferences.Channels = append(slices.Clone(c.config.Preferences.Channels),
				PreferenceChannel{Key: "push", Label: "Push", Via: []string{"push"}})
		}
	}
	app.Middleware(func(m *laravel.Middleware) { m.Web.Append(pushDeviceMiddleware{}) })
	app.Schedule(func(_ context.Context, s *schedule.Schedule) {
		s.Command("inertia-notifications:send-pushes").EveryMinute().WithoutOverlapping()
	})

	return nil
}

// endpoint parses a subscription's endpoint, and reports whether it's an HTTPS URL of a push
// service that the Hosts list.
func (p *pusher) endpoint(endpoint string) (*url.URL, bool) {
	if len(endpoint) > 2048 || !strings.HasPrefix(endpoint, "https://") ||
		strings.ContainsFunc(endpoint, func(r rune) bool { return unicode.IsControl(r) || unicode.IsSpace(r) || r == '\\' }) {
		return nil, false
	}
	u, err := url.Parse(endpoint)
	if err != nil || u.Hostname() == "" || u.User != nil || u.Fragment != "" || strings.Contains(endpoint, "#") {
		return nil, false
	}
	host := asciiLower(u.Hostname())
	for _, pattern := range p.config.Hosts {
		pattern = asciiLower(pattern)
		domain, wildcard := strings.CutPrefix(pattern, "*.")
		if !wildcard {
			if host == pattern {
				return u, true
			}

			continue
		}
		subdomains, ok := strings.CutSuffix(host, "."+domain)
		if ok && !slices.ContainsFunc(strings.Split(subdomains, "."), func(label string) bool {
			return label == "" || strings.ContainsFunc(label, func(r rune) bool {
				return !(r >= 'a' && r <= 'z' || r >= '0' && r <= '9' || r == '-')
			})
		}) {
			return u, true
		}
	}

	return nil, false
}

// asciiLower lowercases the ASCII letters of a host and leaves every other byte as it is, so a
// non-ASCII letter never folds into a listed host.
func asciiLower(host string) string {
	lowered := []byte(host)
	for i, c := range lowered {
		if c >= 'A' && c <= 'Z' {
			lowered[i] = c + 'a' - 'A'
		}
	}

	return string(lowered)
}

// endpointHash returns the hash of a subscription's endpoint, which identifies the device.
func endpointHash(endpoint string) string {
	sum := sha256.Sum256([]byte(endpoint))

	return hex.EncodeToString(sum[:])
}

// subscription is a browser's push subscription, in the JSON format of PushSubscription.toJSON().
type subscription struct {
	Endpoint       *string           `json:"endpoint"`
	ExpirationTime *int64            `json:"expirationTime"`
	Keys           *subscriptionKeys `json:"keys"`
	// Refresh saves the subscription only for a device the user still has, so a removed device
	// stays removed.
	Refresh bool `json:"refresh"`
}

type subscriptionKeys struct {
	P256dh *string `json:"p256dh"`
	Auth   *string `json:"auth"`
}

// validate returns the subscription's endpoint and keys, or the first invalid field, with the
// messages of Laravel Rust.
func (s subscription) validate(p *pusher) (endpoint string, public, auth []byte, err error) {
	switch {
	case s.Endpoint == nil:
		return "", nil, nil, invalidField("request", "missing field `endpoint`")
	case s.Keys == nil:
		return "", nil, nil, invalidField("request", "missing field `keys`")
	case s.Keys.P256dh == nil:
		return "", nil, nil, invalidField("keys", "missing field `p256dh`")
	case s.Keys.Auth == nil:
		return "", nil, nil, invalidField("keys", "missing field `auth`")
	}
	if _, listed := p.endpoint(*s.Endpoint); !listed {
		return "", nil, nil, invalidField("endpoint", "A listed HTTPS push service endpoint is required")
	}
	if s.ExpirationTime != nil && (*s.ExpirationTime < 0 || *s.ExpirationTime > 253402214399999) {
		return "", nil, nil, invalidField("expirationTime", "The expiration must be an in-range Unix timestamp in milliseconds")
	}
	public, ok := decodeKey(*s.Keys.P256dh)
	if !ok {
		return "", nil, nil, invalidField("keys.p256dh", "Invalid P-256 public key")
	}
	if _, err := browserKey(public); err != nil {
		return "", nil, nil, err
	}
	auth, ok = decodeKey(*s.Keys.Auth)
	if !ok || len(auth) != 16 {
		return "", nil, nil, invalidField("keys.auth", "The authentication secret must contain 16 bytes")
	}

	return *s.Endpoint, public, auth, nil
}

// subscribe saves a browser's subscription for the owner, and returns the hash of its endpoint
// for the device cookie. A refresh of a device that the owner no longer has saves nothing and
// returns an empty hash. current is the hash in the browser's cookie, whose device the new
// subscription replaces.
func (p *pusher) subscribe(ctx context.Context, owner, current string, s subscription, agent string) (string, error) {
	endpoint, public, auth, err := s.validate(p)
	if err != nil {
		return "", err
	}
	hash := endpointHash(endpoint)
	if utf8.RuneCountInString(agent) > 1000 {
		agent = string([]rune(agent)[:1000])
	}
	var expires, userAgent any
	if s.ExpirationTime != nil {
		expires = *s.ExpirationTime
	}
	if agent != "" {
		userAgent = agent
	}
	devices := func() *db.Query { return db.Table("inertiaui_push_devices").WhereEq("owner", owner) }

	return writeValue(ctx, func(ctx context.Context) (string, error) {
		if s.Refresh {
			known, err := devices().WhereEq("endpoint_hash", current).Exists(ctx)
			if err != nil || !known {
				return "", err
			}
		}
		// A browser has one endpoint, so the device of an endpoint that another user subscribed
		// moves to this owner.
		_, err := db.Table("inertiaui_push_devices").UpsertSet(ctx, []db.Values{{
			"owner": owner, "endpoint_hash": hash, "endpoint": endpoint, "p256dh": public, "auth": auth,
			"expires_at": expires, "user_agent": userAgent, "vapid_key": p.vapid.publicKey,
			"updated_at": date.Now(ctx).UnixMilli(),
		}}, []string{"endpoint_hash"}, db.Values{
			"owner": db.Excluded("owner"), "endpoint": db.Excluded("endpoint"), "p256dh": db.Excluded("p256dh"),
			"auth": db.Excluded("auth"), "expires_at": db.Excluded("expires_at"), "user_agent": db.Excluded("user_agent"),
			"vapid_key": db.Excluded("vapid_key"), "updated_at": db.Excluded("updated_at"),
			"revision": db.Raw("inertiaui_push_devices.revision + 1"),
		})
		if err != nil {
			return "", err
		}
		id, err := db.Table("inertiaui_push_devices").WhereEq("endpoint_hash", hash).Value[int64](ctx, "id")
		if err != nil {
			return "", err
		}
		if current != "" && current != hash {
			if _, err := devices().WhereEq("endpoint_hash", current).Delete(ctx); err != nil {
				return "", err
			}
		}
		// The owner keeps the devices that were active most recently.
		older, err := devices().WhereNe("id", id).OrderByDesc("updated_at").OrderByDesc("id").Pluck[int64](ctx, "id")
		if err != nil {
			return "", err
		}
		if len(older) >= maxPushDevices {
			if _, err := devices().WhereIn("id", older[maxPushDevices-1:]).Delete(ctx); err != nil {
				return "", err
			}
		}

		return hash, nil
	})
}

// forgetOnAuthChange removes the device of the browser's cookie unless it belongs to the user who
// signed in, such as on a shared computer, and reports whether the browser should forget its
// cookie. An empty owner is a sign-out.
func (p *pusher) forgetOnAuthChange(ctx context.Context, hash, owner string) (bool, error) {
	return writeValue(ctx, func(ctx context.Context) (bool, error) {
		device := func() *db.Query { return db.Table("inertiaui_push_devices").WhereEq("endpoint_hash", hash) }
		owners, err := device().Pluck[string](ctx, "owner")
		if err != nil {
			return false, err
		}
		if owner != "" && len(owners) > 0 && owners[0] == owner {
			return false, nil
		}
		_, err = device().Delete(ctx)

		return true, err
	})
}

// PushDevice is a device of a user that receives pushes, such as a phone or a laptop, as the
// preferences list it.
type PushDevice struct {
	// ID identifies the device, for RemovePushDevice.
	ID int64
	// Browser is the browser of the user agent that subscribed, such as "Firefox", or empty when
	// it's unknown.
	Browser string
	// Platform is the operating system of the user agent, such as "macOS", or empty when it's
	// unknown.
	Platform string
	// ActiveAt is when the device last saved its subscription, which it does on each page it opens
	// while push is on.
	ActiveAt time.Time
	// Current reports whether this is the browser of the request.
	Current bool
}

// MarshalJSON encodes the device as the preferences receive it.
func (d PushDevice) MarshalJSON() ([]byte, error) {
	return marshal(ordered{
		{"id", d.ID}, {"browser", nullable(d.Browser)}, {"platform", nullable(d.Platform)},
		{"activeAt", iso(d.ActiveAt)}, {"current", d.Current},
	})
}

// PushDevicesOf returns the user's devices that receive pushes, the most recently active first.
// When ctx is a request, the device of its browser is Current. Without push, it returns none.
func PushDevicesOf(ctx context.Context, user any) ([]PushDevice, error) {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil || c.push == nil {
		return nil, err
	}
	r, _ := webRequest(ctx)

	return pushDevices(ctx, to.owner(), deviceHash(r))
}

// RemovePushDevice removes one of the user's devices, such as a phone the user no longer has, so
// it receives no more pushes. A device that is gone, or that another user owns, stays as it is.
func RemovePushDevice(ctx context.Context, user any, id int64) error {
	c := centerOf(ctx)
	to, err := c.recipientOf(user)
	if err != nil || c.push == nil {
		return err
	}

	return removePushDevice(ctx, to.owner(), id)
}

// removePushDevice removes the owner's device with this ID.
func removePushDevice(ctx context.Context, owner string, id int64) error {
	return write(ctx, func(ctx context.Context) error {
		_, err := db.Table("inertiaui_push_devices").WhereEq("owner", owner).WhereEq("id", id).Delete(ctx)

		return err
	})
}

// pushDevices lists the owner's devices, and marks the one with the current hash.
func pushDevices(ctx context.Context, owner, current string) ([]PushDevice, error) {
	type row struct {
		ID        int64   `db:"id"`
		Hash      string  `db:"endpoint_hash"`
		UserAgent *string `db:"user_agent"`
		UpdatedAt int64   `db:"updated_at"`
	}
	rows, err := db.Table("inertiaui_push_devices").Select("id", "endpoint_hash", "user_agent", "updated_at").
		WhereEq("owner", owner).OrderByDesc("updated_at").OrderByDesc("id").Get[row](tables(ctx))
	if err != nil {
		return nil, err
	}
	label := func(agent string, names [][2]string) string {
		for _, name := range names {
			if strings.Contains(agent, name[0]) {
				return name[1]
			}
		}

		return ""
	}
	devices := make([]PushDevice, 0, len(rows))
	for _, row := range rows {
		agent := deref(row.UserAgent)
		devices = append(devices, PushDevice{
			ID: row.ID,
			Browser: label(agent, [][2]string{
				{"Edg/", "Edge"}, {"OPR/", "Opera"}, {"Firefox/", "Firefox"}, {"FxiOS/", "Firefox"},
				{"Chrome/", "Chrome"}, {"CriOS/", "Chrome"}, {"Safari/", "Safari"},
			}),
			Platform: label(agent, [][2]string{
				{"iPhone", "iOS"}, {"iPad", "iPadOS"}, {"Android", "Android"}, {"Windows", "Windows"},
				{"Mac OS X", "macOS"}, {"Macintosh", "macOS"}, {"CrOS", "ChromeOS"}, {"Linux", "Linux"},
			}),
			ActiveAt: time.UnixMilli(row.UpdatedAt).UTC(),
			Current:  current != "" && row.Hash == current,
		})
	}

	return devices, nil
}

// webRequest returns the request that ctx belongs to.
func webRequest(ctx context.Context) (*web.Request, bool) {
	if r, ok := ctx.(*web.Request); ok {
		return r, true
	}
	r, ok := ctx.Value(requestKey{}).(*web.Request)

	return r, ok
}

// deviceHash returns the endpoint hash in the request's device cookie, or empty without a valid
// one.
func deviceHash(r *web.Request) string {
	if r == nil {
		return ""
	}
	hash := r.CookieValue(PushDeviceCookie)
	if len(hash) != 64 || strings.ContainsFunc(hash, func(c rune) bool { return !(c >= '0' && c <= '9' || c >= 'a' && c <= 'f') }) {
		return ""
	}

	return hash
}

// deviceCookie returns the cookie that remembers the browser's device, or that forgets it for an
// empty hash.
func deviceCookie(hash string) *http.Cookie {
	if hash == "" {
		return cookie.Forget(PushDeviceCookie)
	}

	return cookie.Forever(PushDeviceCookie, hash)
}

// pushState returns the shared prop's push field: the VAPID public key, the service worker's URL
// with its version, and whether the browser's device belongs to the user. It's nil while push is
// off.
func (c *center) pushState(ctx context.Context, to recipient) (any, error) {
	if c.push == nil {
		return nil, nil
	}
	subscribed := false
	r, _ := webRequest(ctx)
	if hash := deviceHash(r); hash != "" {
		var err error
		subscribed, err = db.Table("inertiaui_push_devices").WhereEq("owner", to.owner()).WhereEq("endpoint_hash", hash).Exists(tables(ctx))
		if err != nil {
			return nil, err
		}
	}
	version := sha256.Sum256(workerScript)

	return ordered{
		{"publicKey", c.push.vapid.publicKey},
		{"worker", c.push.prefix + "/push/worker.js?v=" + hex.EncodeToString(version[:])[:16]},
		{"subscribed", subscribed},
	}, nil
}

// pushRoutes registers the push endpoints, in the JSON group of the notification center's routes.
// They answer 404 while push is off.
func (c *center) pushRoutes(route *routing.Router) {
	route.Post("/push/subscribe", c.pushEndpoint(c.subscribeDevice))
	route.Post("/push/unsubscribe", c.pushEndpoint(c.unsubscribeDevice))
	route.Get("/push/devices", c.pushEndpoint(func(r request) (any, *http.Cookie, error) {
		devices, err := pushDevices(r, r.to.owner(), deviceHash(r.Request))

		return ordered{{"devices", devices}}, nil, err
	}))
	route.Post("/push/devices/{device}/delete", c.pushEndpoint(func(r request) (any, *http.Cookie, error) {
		if mediaType, _, _ := mime.ParseMediaType(r.Header.Get("Content-Type")); !strings.EqualFold(mediaType, "application/json") {
			return nil, nil, errMediaType
		}
		id, err := strconv.ParseInt(r.PathValue("device"), 10, 64)
		if err != nil || id < 0 {
			return nil, nil, errNotFound
		}

		return ordered{{"removed", true}}, nil, removePushDevice(r, r.to.owner(), id)
	}))
}

// pushEndpoint wraps an endpoint whose response may set the device cookie.
func (c *center) pushEndpoint(handle func(r request) (any, *http.Cookie, error)) web.Handler {
	return func(r *web.Request) *web.Response {
		var set *http.Cookie
		res := c.endpoint(func(r request) (any, error) {
			if c.push == nil {
				return nil, errNotFound
			}
			body, cookie, err := handle(r)
			set = cookie

			return body, err
		})(r)
		if set != nil && res.Status < 300 {
			res = res.WithCookie(set)
		}

		return res
	}
}

func (c *center) subscribeDevice(r request) (any, *http.Cookie, error) {
	var input subscription
	if err := parse(r, &input); err != nil {
		return nil, nil, err
	}
	hash, err := c.push.subscribe(r, r.to.owner(), deviceHash(r.Request), input, r.UserAgent())
	if err != nil {
		return nil, nil, err
	}

	return ordered{{"subscribed", hash != ""}}, deviceCookie(hash), nil
}

func (c *center) unsubscribeDevice(r request) (any, *http.Cookie, error) {
	var input struct {
		Endpoint *string `json:"endpoint"`
	}
	if err := parse(r, &input); err != nil {
		return nil, nil, err
	}
	if input.Endpoint == nil {
		return nil, nil, invalidField("request", "missing field `endpoint`")
	}
	if *input.Endpoint == "" || len(*input.Endpoint) > 2048 {
		return nil, nil, invalidField("endpoint", "An endpoint of at most 2048 bytes is required")
	}
	err := write(r, func(ctx context.Context) error {
		_, err := db.Table("inertiaui_push_devices").WhereEq("owner", r.to.owner()).
			WhereEq("endpoint_hash", endpointHash(*input.Endpoint)).Delete(ctx)

		return err
	})

	return ordered{{"subscribed", false}}, deviceCookie(""), err
}

// worker serves the service worker, which browsers fetch without a signed-in user. Browsers
// check it for updates, and the shared prop links it with its version.
func (c *center) worker(r *web.Request) *web.Response {
	if c.push == nil {
		return web.Fail(&web.Error{Status: http.StatusNotFound})
	}

	return web.Text(string(workerScript)).
		WithHeader("Content-Type", "text/javascript; charset=utf-8").
		WithHeader("Cache-Control", "no-cache")
}

// pushDeviceMiddleware keeps the browser's device in step with the signed-in user: once a request
// signs a user out, or signs in another user than the device's, it removes the device and the
// browser's cookie, so the next person on a shared computer doesn't receive the previous user's
// pushes. A failed sign-in changes nothing.
type pushDeviceMiddleware struct{}

func (pushDeviceMiddleware) Handle(r *web.Request, next web.Next) *web.Response {
	if _, err := r.Cookie(PushDeviceCookie); err != nil || !r.HasSession() {
		return next(r)
	}
	before, _ := r.Session().Value[string](session.UserIDKey)
	res := next(r)
	after, _ := r.Session().Value[string](session.UserIDKey)
	c, ok := lookupCenter(r)
	if before == after || !ok || c.push == nil {
		return res
	}

	hash, forget := deviceHash(r), true
	if hash != "" {
		owner := ""
		if after != "" {
			owner = recipient{kind: c.kind, id: after}.owner()
		}
		var err error
		if forget, err = c.push.forgetOnAuthChange(r, hash, owner); err != nil {
			return web.Fail(err)
		}
	}
	if forget {
		res = res.WithCookie(deviceCookie(""))
	}

	return res
}
