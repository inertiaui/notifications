package notifications_test

import (
	"maps"
	"net/http"
	"reflect"
	"testing"
	"time"

	"go.laravel.com/eventtest"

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

func TestPreferencesOnlyListTheRecipientsCategories(t *testing.T) {
	client := newClient(t, nil, fixturePreferences)
	user, other := newUser(t, client, "taylor"), newUser(t, client, "abigail")
	full := body(t, client.ActingAs(&user).GetJSON(prefix+"/preferences"), http.StatusOK)
	categories := full["categories"].([]any)

	for _, tc := range []struct {
		name       string
		user       *User
		allow      []string
		categories []any
		groups     any
	}{
		{"billing role", &user, []string{"security", "unknown", "billing", "security"}, []any{categories[0], categories[2]}, full["groups"]},
		{"comments role", &other, []string{"comments"}, []any{categories[1]}, []any{}},
		{"nothing configured", &user, nil, categories, full["groups"]},
		{"no controls", &user, []string{}, []any{}, []any{}},
		{"unknown keys", &other, []string{"unknown", "*"}, []any{}, []any{}},
		{"visibility restored", &user, nil, categories, full["groups"]},
	} {
		t.Run(tc.name, func(t *testing.T) {
			tc.user.PreferenceCategories = tc.allow
			want := maps.Clone(full)
			want["categories"], want["groups"] = tc.categories, tc.groups
			got := body(t, client.ActingAs(tc.user).GetJSON(prefix+"/preferences"), http.StatusOK)
			if !reflect.DeepEqual(got, want) {
				t.Errorf("the visible preferences are\n%v\nwant\n%v", got, want)
			}
		})
	}
}

func TestPreferenceUpdatesIgnoreHiddenCategories(t *testing.T) {
	for _, source := range []string{"settings page", "application"} {
		t.Run(source, func(t *testing.T) {
			client := newClient(t, nil, fixturePreferences)
			ctx := client.Context()
			user := newUser(t, client, "taylor")
			user.PreferenceCategories = []string{"billing"}
			update(t, ctx, &user, notifications.PreferenceChange{
				Categories:  map[string]map[string]bool{"billing": {"inbox": false}},
				Frequencies: map[string]notifications.Frequency{"billing": notifications.Daily},
			})
			dispatched := eventtest.New(client)
			user.PreferenceCategories = []string{"comments"}
			as := client.ActingAs(&user)
			save := func(change notifications.PreferenceChange) map[string]any {
				t.Helper()

				if source == "settings page" {
					return body(t, as.PostJSON(prefix+"/preferences", map[string]any{
						"preferences": change.Categories, "channels": change.Channels, "frequencies": change.Frequencies,
					}), http.StatusOK)
				}
				if _, err := notifications.UpdatePreferences(ctx, user, change); err != nil {
					t.Fatal(err)
				}

				return body(t, as.GetJSON(prefix+"/preferences"), http.StatusOK)
			}
			change := notifications.PreferenceChange{
				Categories: map[string]map[string]bool{
					"billing": {"inbox": true, "mail": false}, "comments": {"inbox": false}, "unknown": {"mail": false},
				},
				Frequencies: map[string]notifications.Frequency{"billing": notifications.Weekly, "unknown": notifications.Daily},
				Channels:    map[string]bool{"devices": false},
			}
			before := change
			before.Categories = maps.Clone(change.Categories)
			for key, channels := range before.Categories {
				before.Categories[key] = maps.Clone(channels)
			}
			before.Channels, before.Frequencies = maps.Clone(change.Channels), maps.Clone(change.Frequencies)
			saved := save(change)
			if !reflect.DeepEqual(change, before) {
				t.Errorf("saving changed the caller's update from %+v to %+v", before, change)
			}
			if categories := saved["categories"].([]any); len(categories) != 1 || categories[0].(map[string]any)["key"] != "comments" {
				t.Fatalf("the update returned hidden categories: %v", categories)
			}
			if got := saved["categories"].([]any)[0].(map[string]any)["channels"]; !reflect.DeepEqual(got, map[string]any{"inbox": false}) {
				t.Errorf("the visible category wasn't updated: %v", got)
			}
			dispatched.AssertDispatched(func(e notifications.PreferencesChanged[User]) bool {
				return e.User.ID == user.ID && reflect.DeepEqual(e.Categories, map[string]map[string]bool{"comments": {"inbox": false}}) &&
					reflect.DeepEqual(e.Channels, map[string]bool{"devices": false}) && len(e.Frequencies) == 0
			})
			save(notifications.PreferenceChange{
				Categories:  map[string]map[string]bool{"billing": {"inbox": true}},
				Frequencies: map[string]notifications.Frequency{"billing": notifications.Weekly},
			})
			dispatched.AssertDispatchedTimes[notifications.PreferencesChanged[User]](1)

			// With no visible categories, global switches still work, but category choices don't.
			user.PreferenceCategories = []string{}
			empty := save(notifications.PreferenceChange{
				Categories:  map[string]map[string]bool{"billing": {"inbox": true}, "comments": {"inbox": true}},
				Frequencies: map[string]notifications.Frequency{"billing": notifications.Instant},
				Channels:    map[string]bool{"mail": false},
			})
			if !reflect.DeepEqual(empty["categories"], []any{}) || !reflect.DeepEqual(empty["groups"], []any{}) {
				t.Errorf("an empty allowlist returned categories or groups: %v", empty)
			}
			prefs, err := notifications.PreferencesOf(ctx, &user)
			if err != nil {
				t.Fatal(err)
			}
			if prefs.ChannelEnabled("mail") || prefs.ChannelEnabled("devices") || prefs.Frequency("billing") != notifications.Daily {
				t.Errorf("global switches or hidden frequency changed: mail %v, devices %v, billing %s",
					prefs.ChannelEnabled("mail"), prefs.ChannelEnabled("devices"), prefs.Frequency("billing"))
			}
			dispatched.AssertDispatched(func(e notifications.PreferencesChanged[User]) bool {
				return reflect.DeepEqual(e.Channels, map[string]bool{"mail": false}) && len(e.Categories) == 0 && len(e.Frequencies) == 0
			})
			dispatched.AssertDispatchedTimes[notifications.PreferencesChanged[User]](2)

			user.PreferenceCategories = nil
			restored := body(t, as.GetJSON(prefix+"/preferences"), http.StatusOK)["categories"].([]any)
			billing := restored[0].(map[string]any)
			if billing["frequency"] != "daily" || !reflect.DeepEqual(billing["channels"], map[string]any{"inbox": false, "mail": true, "devices": true}) {
				t.Errorf("restoring visibility lost the hidden choices: %v", billing)
			}
			if got := restored[1].(map[string]any)["channels"]; !reflect.DeepEqual(got, map[string]any{"inbox": false}) {
				t.Errorf("a hidden update changed comments: %v", got)
			}
		})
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
