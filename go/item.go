package notifications

import (
	"encoding/json/v2"
	"slices"
	"time"
)

// history is what a row remembers of the deliveries it holds: their IDs, their once keys, and the
// actors of collapsed notifications.
type history struct {
	IDs       []string `json:"ids"`
	ActorKeys []string `json:"actor_keys"`
	Actors    []Actor  `json:"actors"`
	Once      []string `json:"once"`
}

// add records a delivery. A collapsing delivery puts its actor first, keeping five.
func (h *history) add(id string, m Message) {
	h.IDs = append(h.IDs, id)
	if m.Once != "" && !slices.Contains(h.Once, m.Once) {
		h.Once = append(h.Once, m.Once)
		slices.Sort(h.Once)
	}
	if m.Collapse <= 0 || m.Actor == nil {
		return
	}
	key := m.Actor.identity()
	if key == "" {
		return
	}
	if !slices.Contains(h.ActorKeys, key) {
		h.ActorKeys = append(h.ActorKeys, key)
		slices.Sort(h.ActorKeys)
	}
	h.Actors = slices.DeleteFunc(h.Actors, func(a Actor) bool { return a.identity() == key })
	h.Actors = slices.Insert(h.Actors, 0, *m.Actor)
	h.Actors = h.Actors[:min(len(h.Actors), 5)]
}

// item is a stored notification or announcement with its reader's state.
type item struct {
	pk           int64
	id           string
	kind         string
	category     string
	group        string
	context      string
	message      Message
	history      history
	collapsed    bool
	keyed        bool
	announcement bool
	muted        bool
	quiet        bool
	throttled    bool
	created      int64
	expires      *int64
	state        itemState
}

// itemState is a reader's state of an item, as Unix seconds.
type itemState struct {
	read, seen, archived, snoozed *int64
	// result is the saved result of an action: its label and replacements.
	result map[string]any
}

// itemRow is an item as the store's queries select it.
type itemRow struct {
	PK             int64   `db:"pk"`
	ID             string  `db:"id"`
	Owner          *string `db:"owner"`
	Kind           string  `db:"kind"`
	Category       *string `db:"category"`
	GroupKey       *string `db:"group_key"`
	Context        *string `db:"context"`
	UniqueKey      *string `db:"unique_key"`
	Message        string  `db:"message"`
	History        string  `db:"history"`
	Keyed          bool    `db:"keyed"`
	CollapsesUntil *int64  `db:"collapses_until"`
	Quiet          bool    `db:"quiet"`
	Throttled      bool    `db:"throttled"`
	Created        int64   `db:"created"`
	Audience       *string `db:"audience"`
	Expires        *int64  `db:"expires"`
	ReadAt         *int64  `db:"read_at"`
	SeenAt         *int64  `db:"seen_at"`
	ArchivedAt     *int64  `db:"archived_at"`
	SnoozedUntil   *int64  `db:"snoozed_until"`
	Result         *string `db:"result"`
	Muted          int64   `db:"muted"`
}

func deref(value *string) string {
	if value == nil {
		return ""
	}

	return *value
}

// item decodes the row.
func (r itemRow) item() (item, error) {
	it := item{
		pk: r.PK, id: r.ID, kind: r.Kind, category: deref(r.Category), group: deref(r.GroupKey),
		context: deref(r.Context), collapsed: r.CollapsesUntil != nil, keyed: r.Keyed,
		announcement: r.Owner == nil, muted: r.Muted != 0, quiet: r.Quiet, throttled: r.Throttled,
		created: r.Created, expires: r.Expires,
		state: itemState{read: r.ReadAt, seen: r.SeenAt, archived: r.ArchivedAt, snoozed: r.SnoozedUntil},
	}
	if err := json.Unmarshal([]byte(r.Message), &it.message); err != nil {
		return it, err
	}
	if err := json.Unmarshal([]byte(r.History), &it.history); err != nil {
		return it, err
	}
	if r.Result != nil && *r.Result != "null" {
		if err := json.Unmarshal([]byte(*r.Result), &it.state.result); err != nil {
			return it, err
		}
	}

	return it, nil
}

// replacements reads a JSON object of placeholder values, or none.
func replacements(value any) map[string]any {
	replace, _ := value.(map[string]any)

	return replace
}

// serialize returns the item as the frontend receives it, translated for the scope.
func (it item) serialize(s scope, revision any) ordered {
	m := it.message
	var actor any
	actors := []any{}
	actorCount := 0
	if m.Actor != nil {
		actor = ordered{}
		if m.Actor.Name != "" {
			actor = append(actor.(ordered), field{"name", m.Actor.Name})
		}
		if m.Actor.Avatar != "" {
			actor = append(actor.(ordered), field{"avatar", m.Actor.Avatar})
		}
	}
	var names []string
	if it.collapsed {
		for _, a := range it.history.Actors {
			actors = append(actors, a.wire())
			names = append(names, a.Name)
		}
		actorCount = len(it.history.ActorKeys)
	} else if m.Actor != nil {
		actors = append(actors, actor)
		names = append(names, m.Actor.Name)
		actorCount = 1
	}

	actorsText := ""
	switch {
	case len(names) == 0 || names[0] == "":
	case actorCount > 2:
		actorsText = s.text(":name and :count others", map[string]any{"name": names[0], "count": actorCount - 1})
	case actorCount == 2 && len(names) > 1 && names[1] != "":
		actorsText = s.text(":name and :other", map[string]any{"name": names[0], "other": names[1]})
	default:
		actorsText = names[0]
	}
	titleReplace := map[string]any{"actors": actorsText}
	for key, value := range m.Replace {
		titleReplace[key] = value
	}

	actions := []any{}
	for _, action := range m.actions() {
		translate := replacements(action["translate"])
		delete(action, "translate")
		for _, key := range []string{"label", "altText", "result"} {
			if text, ok := action[key].(string); ok {
				action[key] = s.text(text, replacements(translate[key]))
			}
		}
		actions = append(actions, action)
	}

	var result any
	if label, ok := it.state.result["label"].(string); ok {
		result = s.text(label, replacements(it.state.result["translate"]))
	}
	var body any
	if m.Body != "" {
		body = s.text(m.Body, m.BodyReplace)
	}
	total := 1
	if it.collapsed {
		total = len(it.history.IDs)
	}
	var expires any
	if it.expires != nil {
		expires = iso(time.Unix(*it.expires, 0))
	}

	out := ordered{
		{"id", it.id},
		{"type", it.kind},
		{"title", s.text(m.Title, titleReplace)},
		{"body", body},
		{"icon", nullable(m.Icon)},
		{"image", nullable(m.Image)},
		{"url", nullable(m.URL)},
		{"actions", actions},
		{"actor", actor},
		{"actors", actors},
		{"actorCount", actorCount},
		{"total", total},
		{"toast", nullable(string(m.Toast))},
		{"category", nullable(it.category)},
		{"group", nullable(it.group)},
		{"data", m.Data},
		{"readAt", isoOf(it.state.read)},
		{"seenAt", isoOf(it.state.seen)},
		{"archivedAt", isoOf(it.state.archived)},
		{"snoozedUntil", isoOf(it.state.snoozed)},
		{"result", result},
		{"muted", s.muteEnabled && it.muted},
		{"createdAt", iso(time.Unix(it.created, 0))},
		{"revision", revision},
		{"announcement", it.announcement},
		{"expiresAt", expires},
	}
	if it.quiet || it.announcement && (s.quiet || it.category != "" && slices.Contains(s.quietCategories, it.category)) {
		out = append(out, field{"quiet", true})
	}
	if it.context != "" {
		out = append(out, field{"context", it.context})
	}

	return out
}

// stateChange returns the change that the item's new state makes for the recipient's sessions.
func (it item) stateChange(s scope) ordered {
	var result any
	if label, ok := it.state.result["label"].(string); ok {
		result = s.text(label, replacements(it.state.result["translate"]))
	}

	return ordered{
		{"kind", "item"},
		{"id", it.id},
		{"readAt", isoOf(it.state.read)},
		{"seenAt", isoOf(it.state.seen)},
		{"archivedAt", isoOf(it.state.archived)},
		{"snoozedUntil", isoOf(it.state.snoozed)},
		{"result", result},
	}
}

// nullable returns nil for an empty string, which encodes as JSON null.
func nullable(value string) any {
	if value == "" {
		return nil
	}

	return value
}
