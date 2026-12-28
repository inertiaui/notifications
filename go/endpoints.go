package notifications

import (
	"cmp"
	"context"
	"encoding/json/v2"
	"errors"
	"fmt"
	"mime"
	"net/http"
	"net/url"
	"slices"
	"strconv"
	"strings"
	"time"

	"go.laravel.com/auth"
	"go.laravel.com/broadcast"
	"go.laravel.com/date"
	"go.laravel.com/inertia"
	"go.laravel.com/routing"
	"go.laravel.com/web"
)

// routes registers the endpoints that the Vue and React components call.
func (c *center) routes(route *routing.Router) {
	route.Get(c.config.Prefix+"/push/worker.js", c.worker).Name("inertia-notifications.push.worker")
	route.Get(c.config.Prefix+"/{id}/open", c.open).Name("inertia-notifications.open")
	route.Prefix(c.config.Prefix).JSON().Group(func(route *routing.Router) {
		route.Get("/", c.endpoint(c.index)).Name("inertia-notifications.index")
		route.Get("/counts", c.endpoint(c.counts))
		route.Post("/seen/items", c.endpoint(c.seenItems))
		route.Get("/preferences", c.endpoint(c.preferences))
		route.Post("/preferences", c.endpoint(c.updatePreferences))
		c.pushRoutes(route)
		route.Get("/{id}", c.endpoint(c.show))
		route.Post("/{key}", c.endpoint(c.collectionAction))
		route.Post("/{id}/{action}", c.endpoint(c.itemAction))
	})
}

// request is a request to an endpoint of the signed-in user's notification center.
type request struct {
	*web.Request
	to recipient
}

// endpoint wraps a handler that answers a signed-in user with JSON that no cache may keep.
func (c *center) endpoint(handle func(r request) (any, error)) web.Handler {
	return func(r *web.Request) *web.Response {
		to, ok := c.current(r)
		if !ok {
			return web.Fail(auth.ErrUnauthenticated)
		}
		body, err := handle(request{r, to})
		var invalid *invalidError
		var res *web.Response
		switch {
		case errors.As(err, &invalid):
			res = web.JSON(ordered{{"message", invalid.message}, {"errors", ordered{{invalid.field, []string{invalid.message}}}}}).
				WithStatus(http.StatusUnprocessableEntity)
		case errors.Is(err, errNotFound):
			res = web.JSON(ordered{{"message", "Not found."}}).WithStatus(http.StatusNotFound)
		case errors.Is(err, errMediaType):
			res = web.JSON(ordered{{"message", "Expected application/json."}}).WithStatus(http.StatusUnsupportedMediaType)
		case err != nil:
			return web.Fail(err)
		default:
			res = web.JSON(body)
		}

		return res.WithHeader("Cache-Control", "private, no-store")
	}
}

var (
	errNotFound  = errors.New("notifications: not found")
	errMediaType = errors.New("notifications: expected application/json")
)

// parse decodes a JSON request body into dst. An empty body is an empty object.
func parse(r request, dst any) error {
	mediaType, _, _ := mime.ParseMediaType(r.Header.Get("Content-Type"))
	if !strings.EqualFold(mediaType, "application/json") {
		return errMediaType
	}
	body, err := r.PeekBody(1 << 20)
	if err != nil {
		return err
	}
	if len(strings.TrimSpace(string(body))) == 0 {
		body = []byte("{}")
	}
	if err := json.Unmarshal(body, dst); err != nil {
		var semantic *json.SemanticError
		field := "request"
		if errors.As(err, &semantic) && semantic.JSONPointer != "" {
			field = strings.ReplaceAll(strings.TrimPrefix(string(semantic.JSONPointer), "/"), "/", ".")
		}

		return invalidField(field, err.Error())
	}

	return nil
}

// isUUID reports whether id is a UUID such as 9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47.
func isUUID(id string) bool {
	if len(id) != 36 {
		return false
	}
	for i, c := range []byte(id) {
		if i == 8 || i == 13 || i == 18 || i == 23 {
			if c != '-' {
				return false
			}
		} else if !(c >= '0' && c <= '9' || c >= 'a' && c <= 'f' || c >= 'A' && c <= 'F') {
			return false
		}
	}

	return true
}

func validIDs(ids []string, limit int, allowEmpty bool) error {
	valid := (allowEmpty || len(ids) > 0) && len(ids) <= limit
	for _, id := range ids {
		valid = valid && isUUID(id)
	}
	if !valid {
		return invalidField("ids", fmt.Sprintf("Expected up to %d notification UUIDs.", limit))
	}

	return nil
}

func future(ctx context.Context, until *time.Time) (int64, error) {
	if until == nil || !until.After(date.Now(ctx)) {
		return 0, invalidField("until", "Expected a future timestamp.")
	}

	return until.Unix(), nil
}

// offered returns errNotFound for an action the configuration doesn't offer.
func (c *center) offered(action string) error {
	required := map[string]string{
		"archive": "archive", "unarchive": "archive", "snooze": "snooze", "unsnooze": "snooze",
		"mute": "mute", "unmute": "mute", "delete": "delete",
	}[action]
	if required != "" && !c.config.offers(required) {
		return errNotFound
	}

	return nil
}

func mutationOf(ctx context.Context, action string, until *time.Time) (mutation, error) {
	switch action {
	case "read", "unread", "seen", "archive", "unarchive", "unsnooze", "delete":
		return mutation{action: action}, nil
	case "snooze":
		at, err := future(ctx, until)

		return mutation{action: action, until: at}, err
	}

	return mutation{}, invalidField("action", "Unknown batch action.")
}

func (c *center) index(r request) (any, error) {
	query := r.URL.Query()
	options, ok := c.listOptions(query)
	if !ok {
		return nil, invalidField("filter", "Unknown inbox filter.")
	}
	if perPage := query.Get("per_page"); perPage != "" {
		n, err := strconv.Atoi(perPage)
		if err != nil || n < 1 || n > 100 {
			return nil, invalidField("per_page", "Expected a page size from 1 to 100.")
		}
		options.perPage = n
	}
	s, err := c.scopeOf(r, r.to)
	if err != nil {
		return nil, err
	}
	p, err := page(r, s, options)
	if err != nil {
		return nil, err
	}

	return ordered{{"items", p.items}, {"nextCursor", p.nextCursor}, {"counts", p.counts}}, nil
}

// listOptions reads the filter, category and cursor of a list request, and reports false for a
// filter that doesn't exist or that the configuration doesn't offer.
func (c *center) listOptions(query url.Values) (listOptions, bool) {
	options := listOptions{filter: cmp.Or(query.Get("filter"), "all"), category: query.Get("category"), cursor: query.Get("cursor"), perPage: c.config.PerPage}
	switch options.filter {
	case "all", "unread":
		return options, true
	case "archived", "snoozed":
		return options, c.config.offers(strings.TrimSuffix(options.filter, "d"))
	}
	for _, tab := range c.config.Tabs {
		if tab.Key == options.filter {
			options.tabCategory, options.tabData = tab.Category, tab.Data

			return options, true
		}
	}

	return options, false
}

func (c *center) counts(r request) (any, error) {
	s, err := c.scopeOf(r, r.to)
	if err != nil {
		return nil, err
	}
	counts, err := countsOf(r, s)

	return ordered{{"counts", counts}}, err
}

func (c *center) show(r request) (any, error) {
	id := r.PathValue("id")
	if !isUUID(id) {
		return nil, errNotFound
	}
	s, err := c.scopeOf(r, r.to)
	if err != nil {
		return nil, err
	}
	counts, err := countsOf(r, s)
	if err != nil {
		return nil, err
	}
	found, err := find(r, s, id)
	if err != nil {
		return nil, err
	}
	if found == nil {
		return nil, errNotFound
	}

	return ordered{{"item", found}, {"counts", counts}}, nil
}

// changedBy answers a change, and broadcasts it to the user's other tabs.
func (c *center) changedBy(r request, s scope, change any) (any, error) {
	return c.changed(broadcast.ToOthers(r), r.to, s, change)
}

func (c *center) itemAction(r request) (any, error) {
	id, action := r.PathValue("id"), r.PathValue("action")
	if !isUUID(id) {
		return nil, errNotFound
	}
	if err := c.offered(action); err != nil {
		return nil, err
	}
	var input struct {
		Action *int       `json:"action"`
		Until  *time.Time `json:"until"`
	}
	if err := parse(r, &input); err != nil {
		return nil, err
	}
	var change mutation
	switch action {
	case "complete":
		if input.Action == nil {
			return nil, invalidField("action", "Expected an action index.")
		}
		change = mutation{action: action, index: *input.Action}
	case "mute", "unmute":
		change = mutation{action: action}
	case "read", "unread", "archive", "unarchive", "snooze", "unsnooze", "delete":
		var err error
		if change, err = mutationOf(r, action, input.Until); err != nil {
			return nil, err
		}
	default:
		return nil, errNotFound
	}
	s, err := c.scopeOf(r, r.to)
	if err != nil {
		return nil, err
	}
	result, err := mutate(r, s, id, change)
	if err != nil {
		return nil, err
	}
	if result == nil {
		return nil, errNotFound
	}

	return c.changedBy(r, s, result)
}

func (c *center) seenItems(r request) (any, error) {
	var input struct {
		IDs []string `json:"ids"`
	}
	if err := parse(r, &input); err != nil {
		return nil, err
	}
	if err := validIDs(input.IDs, 100, false); err != nil {
		return nil, err
	}
	s, err := c.scopeOf(r, r.to)
	if err != nil {
		return nil, err
	}
	change, err := batch(r, s, input.IDs, mutation{action: "seen"})
	if err != nil {
		return nil, err
	}

	return c.changedBy(r, s, change)
}

func (c *center) collectionAction(r request) (any, error) {
	action := r.PathValue("key")
	s, err := c.scopeOf(r, r.to)
	if err != nil {
		return nil, err
	}
	var change any
	switch {
	case action == "seen" || action == "read" || action == "archive":
		if err := c.offered(action); err != nil {
			return nil, err
		}
		var input struct {
			Before   *time.Time `json:"before"`
			IDs      []string   `json:"ids"`
			Category *string    `json:"category"`
			Read     bool       `json:"read"`
		}
		if err := parse(r, &input); err != nil {
			return nil, err
		}
		if input.IDs != nil {
			if err := validIDs(input.IDs, 1000, true); err != nil {
				return nil, err
			}
		}
		before, ids := date.Now(r).Unix(), []string(nil)
		if input.Before != nil {
			before, ids = input.Before.Unix(), input.IDs
		}
		category := ""
		if input.Category != nil {
			category = *input.Category
		}
		change, err = bulk(r, s, action, before, ids, category, input.Read && action == "archive")
	case action == "batch" && c.config.Selectable:
		var input struct {
			Action *string    `json:"action"`
			IDs    []string   `json:"ids"`
			Until  *time.Time `json:"until"`
		}
		if err := parse(r, &input); err != nil {
			return nil, err
		}
		// A disabled action is refused before the other fields are checked.
		if input.Action != nil {
			if err := c.offered(*input.Action); err != nil {
				return nil, err
			}
		}
		if input.Action == nil {
			return nil, invalidField("action", "Unknown batch action.")
		}
		if err := validIDs(input.IDs, 100, false); err != nil {
			return nil, err
		}
		var m mutation
		if m, err = mutationOf(r, *input.Action, input.Until); err != nil {
			return nil, err
		}
		change, err = batch(r, s, input.IDs, m)
	case (action == "pause" || action == "resume") && c.config.Preferences.Pause.Enabled:
		var input struct {
			Until *time.Time `json:"until"`
		}
		if err := parse(r, &input); err != nil {
			return nil, err
		}
		var until *time.Time
		if action == "pause" {
			if _, err := future(r, input.Until); err != nil {
				return nil, err
			}
			until = input.Until
		}
		prefs, err := c.savePreferences(r, r.to, nil, func(stored *storedPreferences) error {
			stored.PausedUntil = until

			return nil
		})
		if err != nil {
			return nil, err
		}
		change = c.pauseChange(r, prefs)
	default:
		return nil, errNotFound
	}
	if err != nil {
		return nil, err
	}

	return c.changedBy(r, s, change)
}

func (c *center) preferences(r request) (any, error) {
	prefs, err := c.preferencesOf(r, r.to.owner())
	if err != nil {
		return nil, err
	}

	return prefs.listing(c.config.Preferences.forRecipient(r.to), func(key string) string { return c.translateText(r, key) }), nil
}

func (c *center) updatePreferences(r request) (any, error) {
	var update preferenceUpdate
	if err := parse(r, &update); err != nil {
		return nil, err
	}
	if !update.hasChoices() {
		return nil, invalidField("preferences", "At least one preference choice is required.")
	}
	cfg := c.config.Preferences.forRecipient(r.to)
	prefs, err := c.savePreferences(r, r.to, nil, func(stored *storedPreferences) error {
		return stored.apply(cfg, update)
	})
	if err != nil {
		return nil, err
	}

	return prefs.listing(cfg, func(key string) string { return c.translateText(r, key) }), nil
}

// open marks a notification as read and redirects to its URL. Inertia visits a URL on another
// origin with a full page load.
func (c *center) open(r *web.Request) *web.Response {
	to, ok := c.current(r)
	if !ok {
		return web.Fail(auth.ErrUnauthenticated)
	}
	id := r.PathValue("id")
	if !isUUID(id) {
		return web.Fail(&web.Error{Status: http.StatusNotFound})
	}
	s, err := c.scopeOf(r, to)
	if err != nil {
		return web.Fail(err)
	}
	it, change, err := readPersonal(r, s, id)
	if err != nil {
		return web.Fail(err)
	}
	if it == nil {
		return web.Fail(&web.Error{Status: http.StatusNotFound})
	}
	if change != nil {
		if _, err := c.changed(broadcast.ToOthers(r), to, s, change); err != nil {
			return web.Fail(err)
		}
	}

	// Like Laravel PHP, the URL resolves against the request's own origin, and a URL on that
	// origin redirects within the app.
	requested, err := url.Parse(r.FullURL())
	if err != nil {
		return web.Fail(err)
	}
	origin := &url.URL{Scheme: requested.Scheme, Host: requested.Host, Path: "/"}
	location, external := "/", false
	if target, err := url.Parse(it.message.URL); err == nil && it.message.URL != "" {
		resolved := origin.ResolveReference(target)
		switch {
		case resolved.Scheme == origin.Scheme && resolved.Host == origin.Host:
			location = resolved.RequestURI()
			if resolved.Fragment != "" {
				location += "#" + resolved.EscapedFragment()
			}
		case slices.Contains([]string{"http", "https", "mailto", "tel"}, resolved.Scheme):
			location, external = resolved.String(), true
		}
	}
	var res *web.Response
	if external && r.Header.Get("X-Inertia") != "" {
		res = inertia.Location(location)
	} else {
		res = web.Redirect(location)
	}

	return res.WithHeader("Cache-Control", "private, no-store")
}
