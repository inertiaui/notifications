package notifications

import (
	"cmp"
	"context"

	"go.laravel.com/inertia"
	"go.laravel.com/web"
)

// Shared returns the notification center's prop, which the Vue and React components read. Add
// it under [Prop] in the share function of the application's Inertia middleware:
//
//	func share(r *web.Request) (inertia.Props, error) {
//		return inertia.Props{
//			"name":            config.From(r).App.Name,
//			notifications.Prop: notifications.Shared(r),
//		}, nil
//	}
//
// The prop loads when the page renders, and on every partial reload. Guests receive null.
func Shared(r *web.Request) *inertia.Prop {
	c := centerOf(r)

	return inertia.Always(inertia.Func(c.shared))
}

// shared returns the shared prop of the signed-in user: their counts, and the settings of the
// notification center.
func (c *center) shared(ctx context.Context) (any, error) {
	to, ok := c.current(ctx)
	if !ok {
		return nil, nil
	}
	prefs, err := c.preferencesOf(ctx, to.owner())
	if err != nil {
		return nil, err
	}
	s := c.scopeWith(ctx, to, prefs)
	counts, err := countsOf(ctx, s)
	if err != nil {
		return nil, err
	}
	translate := func(key string) string { return c.translateText(ctx, key) }

	actions := []string{}
	for _, action := range []string{"snooze", "archive", "mute", "delete"} {
		if c.config.offers(action) {
			actions = append(actions, action)
		}
	}
	tabs := ordered{}
	for _, tab := range c.config.Tabs {
		var data any = []any{}
		if len(tab.Data) > 0 {
			data = tab.Data
		}
		tabs = append(tabs, field{tab.Key, ordered{
			{"label", translate(cmp.Or(tab.Label, tab.Key))},
			{"category", nullable(tab.Category)},
			{"data", data},
		}})
	}
	categories := ordered{}
	for _, filter := range c.config.CategoryFilter {
		label := filter.Label
		if label == "" {
			category, _ := c.config.Preferences.category(filter.Key)
			label = cmp.Or(category.Label, filter.Key)
		}
		categories = append(categories, field{filter.Key, translate(label)})
	}
	var announcements any
	if c.config.BroadcastAnnouncements {
		announcements = AnnouncementsChannel
	}
	push, err := c.pushState(ctx, to)
	if err != nil {
		return nil, err
	}

	return append(ordered{
		{"url", c.config.Prefix},
		{"channel", to.channel()},
		{"announcementsChannel", announcements},
		{"user", to.identity()},
		{"allowedActions", actions},
		{"selectable", c.config.Selectable},
		{"categoryFilter", emptyAsList(categories)},
		{"tabs", emptyAsList(tabs)},
		{"pause", c.pauseState(ctx, prefs)},
		{"push", push},
	}, counts.fields()...), nil
}

// emptyAsList returns an empty JSON list for an empty object, as Laravel PHP encodes an empty
// array.
func emptyAsList(o ordered) any {
	if len(o) == 0 {
		return []any{}
	}

	return o
}
