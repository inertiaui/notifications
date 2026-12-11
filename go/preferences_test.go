package notifications_test

import (
	"net/http"
	"reflect"
	"testing"
	"time"

	notifications "github.com/inertiaui/notifications/go"
	"github.com/inertiaui/notifications/go/notificationstest"
)

// The scenarios of rust/tests/preferences_digest.rs that need no digest, and the preferences
// fixture that Laravel PHP, Laravel Rust and the frontend share.

// fixturePreferences are the preferences of tests/Fixtures/preferences.json.
func fixturePreferences(cfg *notifications.Config) {
	cfg.Preferences.Channels = append(cfg.Preferences.Channels, notifications.PreferenceChannel{
		Key: "devices", Label: "On your devices", Via: []string{"push"},
	})
	cfg.Preferences.Groups = []notifications.Group{{Key: "account", Label: "Account", Description: "Your payments and sign-ins."}}
	cfg.Preferences.Categories = []notifications.Category{
		{Key: "billing", Label: "Billing", Description: "Invoices and payments.", Group: "account", Digest: true},
		{Key: "comments", Label: "Comments", Channels: []string{"inbox"}},
		{Key: "security", Label: "Security", Group: "account", Locked: true},
	}
	cfg.Preferences.Frequencies = []notifications.Frequency{notifications.Daily, notifications.Weekly}
	cfg.Preferences.NotificationHours.Enabled = true
}

func TestThePreferencesFixtureMatchesTheSavedChoices(t *testing.T) {
	client := newClient(t, nil, fixturePreferences)
	user := newUser(t, client, "taylor")
	as := client.ActingAs(&user)

	saved := body(t, as.PostJSON(prefix+"/preferences", map[string]any{
		"preferences": map[string]any{"billing": map[string]bool{"devices": false}},
		"channels":    map[string]bool{"mail": false},
		"frequencies": map[string]string{"billing": "daily"},
		"notificationHours": map[string]any{
			"enabled": true,
			"days":    map[string]any{"monday": []string{"13:00-17:00", "09:00-12:00"}, "saturday": []string{}, "sunday": []string{}},
		},
	}), http.StatusOK)

	want := fixture(t, "preferences.json")
	if !reflect.DeepEqual(saved, want) {
		t.Errorf("the saved preferences are\n%v\nwant\n%v", saved, want)
	}
	if read := body(t, as.GetJSON(prefix+"/preferences"), http.StatusOK); !reflect.DeepEqual(read, want) {
		t.Errorf("the preferences read back as\n%v", read)
	}
}

func TestInvalidPreferencesChangeNothing(t *testing.T) {
	client := newClient(t, nil, fixturePreferences)
	user := newUser(t, client, "taylor")
	as := client.ActingAs(&user)
	before := body(t, as.GetJSON(prefix+"/preferences"), http.StatusOK)

	for field, input := range map[string]map[string]any{
		"frequencies.billing":             {"channels": map[string]bool{"mail": false}, "frequencies": map[string]string{"billing": "hourly"}},
		"timezone":                        {"preferences": map[string]any{"billing": map[string]bool{"mail": false}}, "timezone": "Mars/Olympus"},
		"notificationHours.days.monday.0": {"channels": map[string]bool{"inbox": false}, "notificationHours": map[string]any{"days": map[string]any{"monday": []string{"9-5"}}}},
		"notificationHours.days":          {"notificationHours": map[string]any{"days": map[string]any{"monday": []string{}, "tuesday": []string{}, "wednesday": []string{}, "thursday": []string{}, "friday": []string{}, "saturday": []string{}, "sunday": []string{}}}},
		"preferences":                     {"timezone": "Europe/Amsterdam"},
	} {
		invalid := body(t, as.PostJSON(prefix+"/preferences", input), http.StatusUnprocessableEntity)
		if _, ok := invalid["errors"].(map[string]any)[field]; !ok {
			t.Errorf("the errors are %v, want one for %s", invalid["errors"], field)
		}
	}
	if after := body(t, as.GetJSON(prefix+"/preferences"), http.StatusOK); !reflect.DeepEqual(after, before) {
		t.Errorf("invalid changes changed the preferences to\n%v", after)
	}

	// A locked category and a channel a category doesn't offer keep their choices.
	changed := body(t, as.PostJSON(prefix+"/preferences", map[string]any{
		"preferences": map[string]any{"security": map[string]bool{"mail": false}, "comments": map[string]bool{"mail": true, "inbox": false}},
	}), http.StatusOK)
	categories := changed["categories"].([]any)
	if comments := categories[1].(map[string]any)["channels"]; !reflect.DeepEqual(comments, map[string]any{"inbox": false}) {
		t.Errorf("the comments category offers %v", comments)
	}
	if security := categories[2].(map[string]any)["channels"].(map[string]any)["mail"]; security != true {
		t.Errorf("the locked category's mail is %v", security)
	}
}

func TestPausesAndNotificationHoursDeliverQuietly(t *testing.T) {
	client := newClient(t, nil, func(cfg *notifications.Config) {
		cfg.Preferences.Categories = []notifications.Category{{Key: "comments"}, {Key: "security", Locked: true}}
		cfg.Preferences.Pause.Enabled = true
		cfg.Preferences.NotificationHours = notifications.NotificationHours{
			Enabled: true,
			Days:    map[string][]string{"sunday": {"22:00-02:00"}},
		}
	})
	ctx := client.Context()
	user := newUser(t, client, "taylor")
	as := client.ActingAs(&user)

	// The hours that a caller reads are a copy of the configured ones.
	before, err := notifications.PreferencesOf(ctx, &user)
	if err != nil {
		t.Fatal(err)
	}
	before.NotificationHours().Days["sunday"][0] = "08:00-09:00"
	if after, err := notifications.PreferencesOf(ctx, &user); err != nil || after.NotificationHours().Days["sunday"][0] != "22:00-02:00" {
		t.Fatalf("changing the hours that were read changed the configured ones: %v", err)
	}

	quiet := func(title string) any {
		t.Helper()

		for _, item := range notificationstest.Messages(t, ctx, &user) {
			if item["title"] == title {
				return item["quiet"]
			}
		}
		t.Fatalf("no notification titled %q", title)

		return nil
	}

	// A Monday at 01:00 falls in Sunday's range, which runs past midnight.
	client.TravelTo(time.Date(2026, 11, 16, 1, 0, 0, 0, time.UTC))
	body(t, as.PostJSON(prefix+"/preferences", map[string]any{"notificationHours": map[string]any{"enabled": true}}), http.StatusOK)
	send(t, ctx, &user, notifications.Message{Title: "Late comment", Category: "comments"})
	client.TravelTo(time.Date(2026, 11, 16, 3, 0, 0, 0, time.UTC))
	send(t, ctx, &user, notifications.Message{Title: "Early comment", Category: "comments"})
	send(t, ctx, &user, notifications.Message{Title: "New sign-in", Category: "security"})
	if quiet("Late comment") != nil || quiet("Early comment") != true || quiet("New sign-in") != nil {
		t.Errorf("quiet: late %v, early %v, locked %v", quiet("Late comment"), quiet("Early comment"), quiet("New sign-in"))
	}

	body(t, as.PostJSON(prefix+"/preferences", map[string]any{"notificationHours": map[string]any{"enabled": false}}), http.StatusOK)
	paused := body(t, as.PostJSON(prefix+"/pause", map[string]any{"until": "2026-11-16T05:00:00Z"}), http.StatusOK)
	if change := paused["change"]; !reflect.DeepEqual(change, map[string]any{"kind": "pause", "until": "2026-11-16T05:00:00+00:00"}) {
		t.Errorf("pausing answers %v", change)
	}
	send(t, ctx, &user, notifications.Message{Title: "Paused comment", Category: "comments"})
	resumed := body(t, as.PostJSON(prefix+"/resume", nil), http.StatusOK)
	if change := resumed["change"]; !reflect.DeepEqual(change, map[string]any{"kind": "pause", "until": nil}) {
		t.Errorf("resuming answers %v", change)
	}
	send(t, ctx, &user, notifications.Message{Title: "Resumed comment", Category: "comments"})
	if quiet("Paused comment") != true || quiet("Resumed comment") != nil {
		t.Errorf("quiet: paused %v, resumed %v", quiet("Paused comment"), quiet("Resumed comment"))
	}
	body(t, as.PostJSON(prefix+"/pause", map[string]any{"until": "2026-11-16T02:00:00Z"}), http.StatusUnprocessableEntity)
}
