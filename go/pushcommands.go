package notifications

import (
	"context"
	stdflag "flag"
	"net"
	"net/url"
	"strconv"
	"strings"
	"unicode"

	laravel "go.laravel.com"
	"go.laravel.com/console"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/str"
)

// pushNotEnabled is the error of a push command while push is off.
const pushNotEnabled = "Web Push is not enabled. Set Push.Enabled in the package's Config, as described in the Web Push guide."

// vapidCommand generates a VAPID key pair, and prints the environment variables to store with the
// application's secrets.
type vapidCommand struct {
	subject string
}

func (*vapidCommand) Name() string { return "inertia-notifications:vapid" }

func (*vapidCommand) Description() string {
	return "Generate the VAPID keys of Web Push, and print them as environment variables"
}

func (v *vapidCommand) Flags(flags *stdflag.FlagSet) {
	flags.StringVar(&v.subject, "subject", "", "The mailto: address or https:// URL where push services may reach you")
}

func (v *vapidCommand) Run(_ context.Context, out *console.Console) error {
	if !checkSubject(v.subject, out) {
		return console.Exit(1)
	}
	publicKey, privateKey, err := generateVAPIDKeys()
	if err != nil {
		return err
	}
	// A pasted assignment stays literal, even for a contact URL with a shell metacharacter.
	subject := v.subject
	if strings.ContainsFunc(subject, func(r rune) bool {
		return !(r < unicode.MaxASCII && (unicode.IsLetter(r) || unicode.IsDigit(r)) || strings.ContainsRune(":@./+_-", r))
	}) {
		subject = "'" + strings.ReplaceAll(subject, "'", `'\''`) + "'"
	}
	out.Line("VAPID_PUBLIC_KEY=" + publicKey)
	out.Line("VAPID_PRIVATE_KEY=" + privateKey)
	out.Line("VAPID_SUBJECT=" + subject)

	return nil
}

// checkPushCommand checks the setup of Web Push: the VAPID subject, the application URL, and the
// devices and pushes in the database.
type checkPushCommand struct{}

func (*checkPushCommand) Name() string { return "inertia-notifications:check-push" }

func (*checkPushCommand) Description() string {
	return "Check the setup of Web Push: the VAPID subject, the application URL, the devices and the queued pushes"
}

func (*checkPushCommand) Run(ctx context.Context, out *console.Console) error {
	push := centerOf(ctx).push
	if push == nil {
		out.Error(pushNotEnabled)

		return console.Exit(1)
	}
	if !checkSubject(push.vapid.subject, out) || !checkOrigin(push.origin, out) {
		return console.Exit(1)
	}
	devices := func() *db.Query { return db.Table("inertiaui_push_devices") }
	total, err := devices().Count(tables(ctx))
	if err != nil {
		return err
	}
	rotated, err := devices().WhereNe("vapid_key", push.vapid.publicKey).Count(tables(ctx))
	if err != nil {
		return err
	}
	expired, err := devices().WhereLt("expires_at", date.Now(ctx).UnixMilli()).Count(tables(ctx))
	if err != nil {
		return err
	}
	queued, err := db.Table("inertiaui_push_jobs").WhereNotNull("payload").Count(tables(ctx))
	if err != nil {
		return err
	}
	out.Success("The VAPID keys and subject are valid.")
	out.Line("Application origin " + push.origin)
	out.Linef("Devices %d (%d on an older key, %d expired)", total, rotated, expired)
	out.Linef("Queued pushes %d", queued)

	return nil
}

// testPushCommand sends a test push to every device of a user, and shows each push service's
// answer.
type testPushCommand struct{}

func (*testPushCommand) Name() string { return "inertia-notifications:test-push" }

func (*testPushCommand) Description() string {
	return "Send a test push to every device of a user, and show each push service's answer"
}

func (*testPushCommand) Arguments() []laravel.Argument {
	return []laravel.Argument{{Name: "ID", Description: "The ID of the user", Required: true}}
}

func (*testPushCommand) Run(ctx context.Context, out *console.Console) error {
	c := centerOf(ctx)
	if c.push == nil {
		out.Error(pushNotEnabled)

		return console.Exit(1)
	}
	if !checkOrigin(c.push.origin, out) {
		return console.Exit(1)
	}
	host := "the application"
	if u, err := url.Parse(c.push.origin); err == nil && u.Hostname() != "" {
		host = u.Hostname()
	}
	id := str.UUID()
	results, err := c.push.send(ctx, recipient{kind: c.kind, id: out.Args[0]}.owner(), pushPayload{
		ID: id, Title: "Test push from " + host, Body: "Pushes reach this device. Click to open the application.",
		Navigate: c.push.origin + "/", Tag: "inertiaui-inbox-" + id, Icon: c.push.config.Icon,
		Timestamp: date.Now(ctx).UnixMilli(),
	})
	if err != nil {
		return err
	}
	if len(results) == 0 {
		out.Error("This user has no subscribed devices.")

		return console.Exit(1)
	}

	return report(results, out)
}

// sendPushesCommand sends the queued pushes that are due. The package schedules it every minute
// while push is enabled.
type sendPushesCommand struct {
	limit int
}

func (*sendPushesCommand) Name() string { return "inertia-notifications:send-pushes" }

func (*sendPushesCommand) Description() string {
	return "Send the queued pushes that are due"
}

func (s *sendPushesCommand) Flags(flags *stdflag.FlagSet) {
	flags.IntVar(&s.limit, "limit", 100, "The most pushes to send in this run")
}

func (s *sendPushesCommand) Run(ctx context.Context, out *console.Console) error {
	push := centerOf(ctx).push
	if push == nil {
		out.Error(pushNotEnabled)

		return console.Exit(1)
	}
	results, err := push.deliverDue(ctx, s.limit)
	if err != nil {
		return err
	}

	return report(results, out)
}

// checkSubject reports whether a VAPID subject is a contact that push services accept, and
// warns about a placeholder domain, which Apple may refuse.
func checkSubject(subject string, out *console.Console) bool {
	if strings.ContainsFunc(subject, func(r rune) bool { return unicode.IsControl(r) || unicode.IsSpace(r) }) {
		out.Error("The VAPID subject must not contain whitespace or control characters.")

		return false
	}
	domain := ""
	if u, err := url.Parse(subject); err == nil {
		switch u.Scheme {
		case "mailto":
			name, host, found := strings.Cut(u.Opaque, "@")
			if found && name != "" && host != "" && !strings.Contains(host, "@") {
				domain = asciiLower(host)
			}
		case "https":
			domain = asciiLower(u.Hostname())
		}
	}
	if domain == "" {
		out.Error("Provide a mailto: address or https:// URL as the VAPID subject.")

		return false
	}
	for _, placeholder := range []string{"localhost", "example.com", "example.org", "example.net"} {
		if domain == placeholder || strings.HasSuffix(domain, "."+placeholder) {
			out.Warn("Apple may refuse a VAPID subject on a placeholder domain. Use your application's own domain.")

			break
		}
	}

	return true
}

// checkOrigin reports whether pushes link to an HTTPS APP_URL, or to a loopback one in
// development.
func checkOrigin(origin string, out *console.Console) bool {
	u, err := url.Parse(origin)
	if err == nil && u.Scheme == "https" {
		return true
	}
	if err == nil && u.Scheme == "http" {
		host := asciiLower(u.Hostname())
		ip := net.ParseIP(host)
		if host == "localhost" || strings.HasSuffix(host, ".localhost") || ip != nil && ip.IsLoopback() {
			return true
		}
	}
	out.Error("Web Push needs an HTTPS APP_URL, or a loopback one such as http://localhost.")

	return false
}

// report shows each push service's answer, and fails unless every device accepted its push.
func report(results []pushResult, out *console.Console) error {
	accepted := 0
	for _, result := range results {
		status := "Not sent"
		if result.status != 0 {
			status = strconv.Itoa(result.status)
		}
		reason := strings.Map(func(r rune) rune {
			if unicode.IsControl(r) {
				return -1
			}

			return r
		}, result.reason)
		out.Line(strings.TrimRight("Device "+strconv.FormatInt(result.device, 10)+"  "+status+" "+reason, " "))
		if result.delivered() {
			accepted++
		}
	}
	out.Linef("%d/%d devices accepted a push.", accepted, len(results))
	if accepted != len(results) {
		return console.Exit(1)
	}

	return nil
}
