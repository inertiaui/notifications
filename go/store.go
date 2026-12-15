package notifications

import (
	"cmp"
	"context"
	"encoding/base64"
	"encoding/json/v2"
	"errors"
	"slices"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/db"
)

// mutation is a change to inbox items, applied for the scope's recipient only.
type mutation struct {
	action string
	// until is the end of a snooze, in Unix seconds.
	until int64
	// result is the result that the result action saves, or nil to remove it.
	result map[string]any
	// index is the action whose result complete saves.
	index int
}

// orNull adds "or column is null" to a condition group.
func orNull(q *db.Query, column string) *db.Query {
	return q.OrWhereGroup(func(q *db.Query) *db.Query { return q.WhereNull(column) })
}

// stringOrNil returns nil for an empty string, which queries write as NULL.
func stringOrNil(value string) any {
	if value == "" {
		return nil
	}

	return value
}

// active filters out archived items and items snoozed past at.
func active(q *db.Query, at int64) *db.Query {
	return q.WhereNull("archived_at").WhereGroup(func(q *db.Query) *db.Query {
		return q.WhereNull("snoozed_until").OrWhereLe("snoozed_until", at)
	})
}

// personalRows selects personal rows with their owner's state and mute, for changes that span
// recipients.
func personalRows() *db.Query {
	return db.Table("iun_items as i").
		LeftJoinOn("iun_state as s", func(q *db.Query) *db.Query {
			return q.WhereColumn("s.item", "=", "i.pk").WhereColumn("s.owner", "=", "i.owner")
		}).
		LeftJoinOn("iun_mutes as m", func(q *db.Query) *db.Query {
			return q.WhereColumn("m.group_key", "=", "i.group_key").WhereColumn("m.owner", "=", "i.owner")
		}).
		Select("i.*", "s.read_at", "s.seen_at", "s.archived_at", "s.snoozed_until", "s.result").
		SelectRaw("case when m.group_key is null then 0 else 1 end as muted").
		WhereNotNull("i.owner")
}

// visible selects the items the scope may see: its personal notifications, in its context unless
// acrossContexts, and the announcements of its context and audiences that it hasn't dismissed,
// that haven't expired, and whose category it hasn't turned off. Without full, it selects only
// the columns that counts and bulk changes read.
func visible(s scope, at int64, acrossContexts, full bool) *db.Query {
	q := db.Table("iun_items as i").LeftJoinOn("iun_state as s", func(q *db.Query) *db.Query {
		return q.WhereColumn("s.item", "=", "i.pk").WhereEq("s.owner", s.owner)
	})
	if full {
		q = q.LeftJoinOn("iun_mutes as m", func(q *db.Query) *db.Query {
			return q.WhereColumn("m.group_key", "=", "i.group_key").WhereEq("m.owner", s.owner)
		}).Select("i.*", "s.result").SelectRaw("case when m.group_key is null then 0 else 1 end as muted")
	} else {
		q = q.Select("i.pk", "i.id", "i.category", "i.created")
	}

	return q.Select("s.read_at", "s.seen_at", "s.archived_at", "s.snoozed_until").WhereGroup(func(q *db.Query) *db.Query {
		return q.WhereGroup(func(q *db.Query) *db.Query {
			q = q.WhereEq("i.owner", s.owner)
			if s.context != "" && !acrossContexts {
				q = q.WhereGroup(func(q *db.Query) *db.Query { return orNull(q.WhereEq("i.context", s.context), "i.context") })
			}

			return q
		}).OrWhereGroup(func(q *db.Query) *db.Query {
			q = q.WhereNull("i.owner").WhereNull("s.dismissed_at").
				WhereGroup(func(q *db.Query) *db.Query { return orNull(q.WhereGt("i.expires", at), "i.expires") }).
				WhereGroup(func(q *db.Query) *db.Query {
					return orNull(q.Where("i.context", "=", stringOrNil(s.context)), "i.context")
				})
			if len(s.audiences) > 0 {
				q = q.WhereGroup(func(q *db.Query) *db.Query { return orNull(q.WhereIn("i.audience", s.audiences), "i.audience") })
			} else {
				q = q.WhereNull("i.audience")
			}
			if len(s.disabled) > 0 {
				q = q.WhereGroup(func(q *db.Query) *db.Query { return orNull(q.WhereNotIn("i.category", s.disabled), "i.category") })
			}

			return q
		})
	})
}

func visibleItems(s scope, at int64, acrossContexts bool) *db.Query {
	return db.TableSub(visible(s, at, acrossContexts, true), "visible")
}

// rowsOf decodes rows into items.
func rowsOf(rows []itemRow) ([]item, error) {
	items := make([]item, 0, len(rows))
	for _, row := range rows {
		it, err := row.item()
		if err != nil {
			return nil, err
		}
		items = append(items, it)
	}

	return items, nil
}

// getItem returns a visible item by ID, from any context, or nil.
func getItem(ctx context.Context, s scope, id string, at int64) (*item, error) {
	rows, err := visibleItems(s, at, true).WhereEq("id", id).
		// A personal notification wins over an announcement with the same ID.
		OrderByRaw("case when owner is null then 1 else 0 end").Limit(1).Get[itemRow](tables(ctx))
	if err != nil || len(rows) == 0 {
		return nil, err
	}
	it, err := rows[0].item()

	return &it, err
}

// now returns the application's time in Unix seconds.
func now(ctx context.Context) int64 {
	return date.Now(ctx).Unix()
}

// revision returns the application's time in microseconds, which orders the changes the frontend
// receives.
func revision(ctx context.Context) int64 {
	return date.Now(ctx).UnixMicro()
}

// counts are the unread and unseen items of a scope, and its newest items.
type counts struct {
	unread, unseen int64
	categories     map[string]int64
	latest         *int64
	latestIDs      []string
	revision       int64
	context        string
}

// MarshalJSON writes the counts as Laravel PHP does, with an empty list for no categories.
func (c counts) MarshalJSON() ([]byte, error) {
	return c.fields().MarshalJSON()
}

// fields returns the counts as the fields of a JSON object, which the shared prop extends.
func (c counts) fields() ordered {
	var categories any = []any{}
	if len(c.categories) > 0 {
		list := ordered{}
		for _, key := range sortedKeys(c.categories) {
			list = append(list, field{key, c.categories[key]})
		}
		categories = list
	}
	out := ordered{
		{"unread", c.unread},
		{"unseen", c.unseen},
		{"categories", categories},
		{"latest", isoOf(c.latest)},
		{"latestIds", c.latestIDs},
		{"revision", c.revision},
	}
	if c.context != "" {
		out = append(out, field{"context", c.context})
	}

	return out
}

// countRow is a category's unread and unseen counts, or one of the newest items.
type countRow struct {
	Category *string `db:"category"`
	Unread   int64   `db:"unread"`
	Unseen   int64   `db:"unseen"`
	ID       *string `db:"id"`
	Created  *int64  `db:"created"`
}

// countsOf reads a scope's counts. One statement reads the category counts and the newest items,
// so they agree on every database.
func countsOf(ctx context.Context, s scope) (counts, error) {
	at, rev := now(ctx), revision(ctx)
	from := func() *db.Query { return db.TableSub(visible(s, at, false, false), "visible") }
	categories := active(from().Select("category").
		SelectRaw("sum(case when read_at is null then 1 else 0 end) as unread").
		SelectRaw("sum(case when seen_at is null then 1 else 0 end) as unseen").
		SelectRaw("null as id").SelectRaw("null as created"), at).
		GroupBy("category")
	newest := from().SelectRaw("max(created)")
	latest := from().SelectRaw("null as category").SelectRaw("0 as unread").SelectRaw("0 as unseen").
		Select("id", "created").WhereEq("created", newest)
	rows, err := categories.UnionAll(latest).Get[countRow](tables(ctx))
	if err != nil {
		return counts{}, err
	}

	c := counts{revision: rev, context: s.context, categories: map[string]int64{}}
	for _, row := range rows {
		if row.ID != nil {
			c.latestIDs = append(c.latestIDs, *row.ID)
			c.latest = row.Created

			continue
		}
		c.unread += row.Unread
		c.unseen += row.Unseen
		if row.Unread > 0 && row.Category != nil {
			c.categories[*row.Category] = row.Unread
		}
	}
	slices.Sort(c.latestIDs)

	return c, nil
}

// listOptions are the filter, category and cursor of a list request.
type listOptions struct {
	filter      string
	category    string
	cursor      string
	perPage     int
	tabCategory string
	tabData     map[string]any
}

// cursor is a position in the inbox's order.
type cursor struct {
	Created  int64  `json:"created"`
	ID       string `json:"id"`
	Previous bool   `json:"previous,omitzero"`
}

func (c cursor) encode() string {
	encoded, _ := json.Marshal(c)

	return base64.RawURLEncoding.EncodeToString(encoded)
}

func decodeCursor(value string) *cursor {
	decoded, err := base64.RawURLEncoding.DecodeString(value)
	if value == "" || err != nil {
		return nil
	}
	var c cursor
	if json.Unmarshal(decoded, &c) != nil || c.ID == "" {
		return nil
	}

	return &c
}

// inboxPage is a cursor page of a scope's items, newest first.
type inboxPage struct {
	items                  []any
	previousCursor, cursor any
	nextCursor             any
	counts                 counts
}

// tabData filters by the value at a key of the message's data. The value must equal it, so an
// array that holds the value doesn't match. SQLite compares the JSON type too, so a JSON true
// doesn't match the number 1, and the other databases compare as Where compares a JSON path.
func tabData(q *db.Query, key string, value any) *db.Query {
	encoded, _ := marshal(value)

	return q.WhereGroupOn(func(conn *db.DB, q *db.Query) *db.Query {
		if conn.Dialect() == db.SQLite {
			return q.WhereRaw("exists (select 1 from json_each(message, '$.meta') t where t.key = ? and t.value = json_extract(?, '$') and t.type = json_type(?, '$'))",
				key, string(encoded), string(encoded))
		}

		return q.Where("message->meta->"+key, "=", value)
	})
}

// page returns a cursor page of a scope's items, with the counts read in the same transaction.
func page(ctx context.Context, s scope, options listOptions) (inboxPage, error) {
	at := now(ctx)
	position := decodeCursor(options.cursor)
	previous := position != nil && position.Previous
	q := visibleItems(s, at, false)
	switch options.filter {
	case "archived":
		q = q.WhereNotNull("archived_at")
	case "snoozed":
		q = q.WhereNull("archived_at").WhereGt("snoozed_until", at)
	case "unread":
		q = active(q, at).WhereNull("read_at")
	default:
		q = active(q, at)
	}
	for _, category := range []string{options.category, options.tabCategory} {
		if category != "" {
			q = q.WhereEq("category", category)
		}
	}
	for _, key := range sortedKeys(options.tabData) {
		q = tabData(q, key, options.tabData[key])
	}
	if position != nil {
		operator := "<"
		if previous {
			operator = ">"
		}
		q = q.WhereGroup(func(q *db.Query) *db.Query {
			return q.Where("created", operator, position.Created).OrWhereGroup(func(q *db.Query) *db.Query {
				return q.WhereEq("created", position.Created).Where("id", operator, position.ID)
			})
		})
	}
	if previous {
		q = q.OrderBy("created").OrderBy("id")
	} else {
		q = q.OrderByDesc("created").OrderByDesc("id")
	}
	q = q.Limit(options.perPage + 1)

	type read struct {
		counts counts
		rows   []itemRow
	}
	result, err := db.TransactionValue(tables(ctx), func(ctx context.Context) (read, error) {
		c, err := countsOf(ctx, s)
		if err != nil {
			return read{}, err
		}
		rows, err := q.Get[itemRow](ctx)

		return read{c, rows}, err
	})
	if err != nil {
		return inboxPage{}, err
	}
	rows := result.rows
	hasMore := len(rows) > options.perPage
	rows = rows[:min(len(rows), options.perPage)]
	if previous {
		slices.Reverse(rows)
	}
	items, err := rowsOf(rows)
	if err != nil {
		return inboxPage{}, err
	}

	p := inboxPage{items: []any{}, counts: result.counts}
	mayGoBack, mayGoForward := position != nil, hasMore
	if previous {
		mayGoBack, mayGoForward = hasMore, true
	}
	if len(items) > 0 && mayGoBack {
		p.previousCursor = cursor{Created: items[0].created, ID: items[0].id, Previous: true}.encode()
	}
	if len(items) > 0 && mayGoForward {
		last := items[len(items)-1]
		p.nextCursor = cursor{Created: last.created, ID: last.id}.encode()
	}
	if position != nil {
		p.cursor = options.cursor
	}
	for _, it := range items {
		p.items = append(p.items, it.serialize(s, result.counts.revision))
	}

	return p, nil
}

// find returns a visible item by ID, serialized for the scope, or nil. Unlike lists, it finds
// personal notifications of other contexts.
func find(ctx context.Context, s scope, id string) (any, error) {
	it, err := getItem(ctx, s, id, now(ctx))
	if err != nil || it == nil {
		return nil, err
	}

	return it.serialize(s, revision(ctx)), nil
}

// recordOutcome is what recording a delivery did.
type recordOutcome struct {
	item item
	// changed reports whether the delivery stored, replaced or collapsed a row, rather than
	// returning an existing row unchanged.
	changed bool
	// throttled reports whether the row's latest delivery exceeded its category's throttle.
	throttled bool
}

var (
	errRowDisappeared     = errors.New("notifications: the inbox row disappeared")
	errAnnouncementResult = errors.New("notifications: an announcement can't have a result")
)

// record stores a delivery of the notification type kind under the delivery ID id. A replayed
// delivery ID, or a once key the recipient already has, returns the stored row unchanged.
// imported is when an imported notification was sent and read, in Unix seconds.
type imported struct {
	sent int64
	read *int64
}

func record(ctx context.Context, s scope, id, kind string, m Message, quiet bool, throttle *Throttle, from *imported) (recordOutcome, error) {
	if err := m.Validate(); err != nil {
		return recordOutcome{}, err
	}
	key := cmp.Or(m.Key, m.Once)

	return writeValue(ctx, func(ctx context.Context) (recordOutcome, error) {
		at := now(ctx)
		if from != nil {
			at = from.sent
		}
		existing, err := db.Table("iun_items as i").Join("iun_delivery_ids as d", "d.item", "=", "i.pk").
			WhereEq("d.owner", s.owner).WhereEq("d.delivery", id).Pluck[string](ctx, "i.id")
		if err != nil {
			return recordOutcome{}, err
		}
		delivered := len(existing) > 0
		if !delivered && key != "" {
			if existing, err = db.Table("iun_items").WhereEq("owner", s.owner).WhereEq("unique_key", key).Pluck[string](ctx, "id"); err != nil {
				return recordOutcome{}, err
			}
		}
		if len(existing) == 0 && m.Collapse > 0 {
			existing, err = db.Table("iun_items as i").LeftJoinOn("iun_state as s", func(q *db.Query) *db.Query {
				return q.WhereColumn("s.item", "=", "i.pk").WhereColumn("s.owner", "=", "i.owner")
			}).
				WhereEq("i.owner", s.owner).Where("i.context", "=", stringOrNil(m.Context)).
				WhereEq("i.group_key", m.Group).WhereGt("i.collapses_until", at).WhereNull("s.archived_at").
				WhereGroup(func(q *db.Query) *db.Query { return orNull(q.WhereLe("s.snoozed_until", at), "s.snoozed_until") }).
				OrderByDesc("i.collapses_until").OrderByDesc("i.pk").Limit(1).Pluck[string](ctx, "i.id")
			if err != nil {
				return recordOutcome{}, err
			}
		}

		var target string
		var pk int64
		var h history
		if len(existing) > 0 {
			target = existing[0]
			row, err := getItem(ctx, s, target, at)
			if err != nil {
				return recordOutcome{}, err
			}
			if row == nil {
				return recordOutcome{}, errRowDisappeared
			}
			// An import never changes a stored notification, such as the one that holds its key now.
			replacing := m.Key != "" && row.keyed && (m.Once == "" || !slices.Contains(row.history.Once, m.Once))
			if delivered || from != nil || !replacing && m.Collapse <= 0 {
				return recordOutcome{item: *row, throttled: row.throttled}, nil
			}
			pk, h = row.pk, row.history
		}

		throttled := false
		if throttle != nil && m.Category != "" {
			type window struct {
				Hits    int64 `db:"hits"`
				Expires int64 `db:"expires"`
			}
			windows, err := db.Table("iun_throttles").Select("hits", "expires").
				WhereEq("owner", s.owner).WhereEq("category", m.Category).Get[window](ctx)
			if err != nil {
				return recordOutcome{}, err
			}
			current := window{Hits: 1, Expires: at + int64(throttle.Per/time.Second)}
			if len(windows) > 0 && windows[0].Expires > at {
				current = window{Hits: windows[0].Hits + 1, Expires: windows[0].Expires}
			}
			_, err = db.Table("iun_throttles").Upsert(ctx, []db.Values{{
				"owner": s.owner, "category": m.Category, "hits": current.Hits, "expires": current.Expires,
			}}, []string{"owner", "category"}, []string{"hits", "expires"})
			if err != nil {
				return recordOutcome{}, err
			}
			throttled = current.Hits > int64(throttle.Limit)
		}

		h.add(id, m)
		message, err := marshal(m)
		if err != nil {
			return recordOutcome{}, err
		}
		stored, err := marshal(h)
		if err != nil {
			return recordOutcome{}, err
		}
		if pk != 0 {
			_, err = db.Table("iun_items").WhereEq("pk", pk).Update(ctx, db.Values{
				"kind": kind, "category": stringOrNil(m.Category), "group_key": stringOrNil(m.Group),
				"context": stringOrNil(m.Context), "message": string(message), "history": string(stored),
				"created": at, "quiet": quiet, "throttled": throttled,
			})
			if err != nil {
				return recordOutcome{}, err
			}
			reset := db.Values{"read_at": nil, "seen_at": nil, "result": nil}
			// A replacement by key brings the row back to the top of the inbox.
			if m.Key != "" {
				reset["archived_at"], reset["snoozed_until"] = nil, nil
			}
			if _, err := db.Table("iun_state").WhereEq("item", pk).WhereEq("owner", s.owner).Update(ctx, reset); err != nil {
				return recordOutcome{}, err
			}
		} else {
			var collapses any
			if m.Collapse > 0 {
				collapses = at + int64(m.Collapse/time.Second)
			}
			// InsertGetID reads back a column named id, which holds the UUID here, so the primary key
			// is read by the owner's unique ID.
			err = db.Table("iun_items").Insert(ctx, db.Values{
				"id": id, "owner": s.owner, "kind": kind, "category": stringOrNil(m.Category),
				"group_key": stringOrNil(m.Group), "context": stringOrNil(m.Context),
				"unique_key": stringOrNil(key), "message": string(message), "history": string(stored),
				"keyed": m.Key != "", "collapses_until": collapses, "quiet": quiet,
				"throttled": throttled, "created": at,
			})
			if err != nil {
				return recordOutcome{}, err
			}
			if pk, err = db.Table("iun_items").WhereEq("owner", s.owner).WhereEq("id", id).Value[int64](ctx, "pk"); err != nil {
				return recordOutcome{}, err
			}
			target = id
		}
		if err := db.Table("iun_delivery_ids").Insert(ctx, db.Values{"owner": s.owner, "delivery": id, "item": pk}); err != nil {
			return recordOutcome{}, err
		}
		// An imported notification counts as seen when it was sent.
		if from != nil {
			if err := writeState(ctx, pk, s.owner, itemState{read: from.read, seen: &from.sent}); err != nil {
				return recordOutcome{}, err
			}
		}
		row, err := getItem(ctx, s, target, at)
		if err != nil {
			return recordOutcome{}, err
		}
		if row == nil {
			return recordOutcome{}, errRowDisappeared
		}

		return recordOutcome{item: *row, changed: true, throttled: throttled}, nil
	})
}

// storedDelivery is what became of an earlier delivery, looked up by its delivery ID.
type storedDelivery struct {
	rowID      string
	superseded bool
	read       bool
	archived   bool
	message    Message
	// item is the row, as the recipient's notification center holds it.
	item item
}

// lookup finds the row that holds a delivery, after it collapsed into a row or replaced one by
// key, or returns nil.
func lookup(ctx context.Context, owner, deliveryID string) (*storedDelivery, error) {
	rows, err := visibleItems(plainScope(owner), now(ctx), true).
		Join("iun_delivery_ids as d", "d.item", "=", "visible.pk").Select("visible.*").
		WhereEq("d.owner", owner).WhereEq("d.delivery", deliveryID).Limit(1).Get[itemRow](tables(ctx))
	if err != nil || len(rows) == 0 {
		return nil, err
	}
	it, err := rows[0].item()
	if err != nil {
		return nil, err
	}
	ids := it.history.IDs

	return &storedDelivery{
		rowID:      it.id,
		superseded: it.keyed && len(ids) > 0 && ids[len(ids)-1] != deliveryID,
		read:       it.state.read != nil,
		archived:   it.state.archived != nil,
		message:    it.message,
		item:       it,
	}, nil
}

// muted reports whether the owner muted the thread of this group key.
func muted(ctx context.Context, owner, group string) (bool, error) {
	return db.Table("iun_mutes").WhereEq("owner", owner).WhereEq("group_key", group).Exists(tables(ctx))
}

func writeMute(ctx context.Context, owner, group string, mute bool) error {
	if mute {
		_, err := db.Table("iun_mutes").InsertOrIgnore(ctx, db.Values{"owner": owner, "group_key": group})

		return err
	}
	_, err := db.Table("iun_mutes").WhereEq("owner", owner).WhereEq("group_key", group).Delete(ctx)

	return err
}

// readPersonal marks a personal notification as read, and returns it with the change for the
// recipient's sessions, which is nil when it was read already.
func readPersonal(ctx context.Context, s scope, id string) (*item, any, error) {
	type read struct {
		item   *item
		change any
	}
	result, err := writeValue(ctx, func(ctx context.Context) (read, error) {
		at := now(ctx)
		it, err := getItem(ctx, s, id, at)
		if err != nil || it == nil || it.announcement {
			return read{}, err
		}
		if it.state.read != nil {
			return read{item: it}, nil
		}
		if err := apply(ctx, s, it, mutation{action: "read"}, at); err != nil {
			return read{}, err
		}

		return read{item: it, change: it.stateChange(s)}, nil
	})

	return result.item, result.change, err
}

// mutate applies a mutation to one visible item and returns the change for the recipient's
// sessions. It returns nil when the item isn't visible, or for mute, unmute or complete on an
// announcement.
func mutate(ctx context.Context, s scope, id string, change mutation) (any, error) {
	return writeValue(ctx, func(ctx context.Context) (any, error) {
		at := now(ctx)
		target, err := getItem(ctx, s, id, at)
		if err != nil || target == nil {
			return nil, err
		}
		switch change.action {
		case "mute", "unmute":
			if target.announcement {
				return nil, nil
			}
			if target.group == "" {
				return nil, invalidField("action", "the notification has no group to mute")
			}
			mute := change.action == "mute"
			if err := writeMute(ctx, s.owner, target.group, mute); err != nil {
				return nil, err
			}

			return ordered{{"kind", "mute"}, {"group", target.group}, {"muted", mute}}, nil
		case "delete":
			if err := deleteOne(ctx, s, *target, at); err != nil {
				return nil, err
			}

			return ordered{{"kind", "delete"}, {"ids", []string{id}}}, nil
		}
		if target.announcement && change.action == "complete" {
			return nil, nil
		}
		if target.announcement && change.action == "result" {
			return nil, errAnnouncementResult
		}
		if err := apply(ctx, s, target, change, at); err != nil {
			return nil, err
		}

		return target.stateChange(s), nil
	})
}

// deleteOne deletes a personal notification, or dismisses an announcement for the recipient.
func deleteOne(ctx context.Context, s scope, target item, at int64) error {
	if target.announcement {
		_, err := db.Table("iun_state").Upsert(ctx, []db.Values{{"item": target.pk, "owner": s.owner, "dismissed_at": at}},
			[]string{"item", "owner"}, []string{"dismissed_at"})

		return err
	}
	_, err := db.Table("iun_items").WhereEq("pk", target.pk).Delete(ctx)

	return err
}

// apply changes an item's state and saves it.
func apply(ctx context.Context, s scope, target *item, change mutation, at int64) error {
	state := &target.state
	switch change.action {
	case "read":
		if state.read == nil {
			state.read = &at
			state.seen = cmp.Or(state.seen, &at)
		}
	case "unread":
		state.read = nil
	case "seen":
		state.seen = cmp.Or(state.seen, &at)
	case "archive":
		state.archived = cmp.Or(state.archived, &at)
	case "unarchive":
		state.archived = nil
	case "snooze":
		state.snoozed = &change.until
	case "unsnooze":
		state.snoozed = nil
	case "complete":
		actions := target.message.actions()
		if change.index < 0 || change.index >= len(actions) {
			return invalidField("action", "invalid action index")
		}
		label, ok := actions[change.index]["result"].(string)
		if !ok {
			return invalidField("action", "the action has no result")
		}
		state.result = map[string]any{"label": label, "translate": replacements(actions[change.index]["translate"])["result"]}
	case "result":
		state.result = change.result
	default:
		return invalidField("action", "unsupported inbox state change")
	}

	return writeState(ctx, target.pk, s.owner, *state)
}

func writeState(ctx context.Context, pk int64, owner string, state itemState) error {
	var result any
	if state.result != nil {
		encoded, err := marshal(state.result)
		if err != nil {
			return err
		}
		result = string(encoded)
	}
	_, err := db.Table("iun_state").Upsert(ctx, []db.Values{{
		"item": pk, "owner": owner, "read_at": state.read, "seen_at": state.seen,
		"archived_at": state.archived, "snoozed_until": state.snoozed, "result": result,
	}}, []string{"item", "owner"}, []string{"read_at", "seen_at", "archived_at", "snoozed_until", "result"})

	return err
}

// batch applies a mutation to the visible items with these IDs in the scope's context, and
// returns the change that lists the IDs it changed.
func batch(ctx context.Context, s scope, ids []string, change mutation) (any, error) {
	if slices.Contains([]string{"mute", "unmute", "complete"}, change.action) {
		return nil, invalidField("action", "unsupported batch action")
	}
	at := now(ctx)
	changed, err := writeValue(ctx, func(ctx context.Context) ([]string, error) {
		rows, err := db.TableSub(visible(s, at, false, true), "visible").WhereIn("id", ids).OrderBy("pk").Get[itemRow](ctx)
		if err != nil {
			return nil, err
		}
		items, err := rowsOf(rows)
		if err != nil {
			return nil, err
		}
		changed := []string{}
		for _, it := range items {
			if change.action == "delete" {
				err = deleteOne(ctx, s, it, at)
			} else {
				err = apply(ctx, s, &it, change, at)
			}
			if err != nil {
				return nil, err
			}
			changed = append(changed, it.id)
		}

		return changed, nil
	})
	if err != nil {
		return nil, err
	}
	if change.action == "delete" {
		return ordered{{"kind", "delete"}, {"ids", changed}}, nil
	}
	out := ordered{{"kind", "items"}, {"action", change.action}, {"ids", changed}, {"at", iso(time.Unix(at, 0))}}
	if change.action == "snooze" {
		out = append(out, field{"until", iso(time.Unix(change.until, 0))})
	}

	return out, nil
}

// bulk marks the visible items created until before as read or seen, or archives them, and
// returns the change. With ids, items created at before itself count only when listed.
func bulk(ctx context.Context, s scope, action string, before int64, ids []string, category string, onlyRead bool) (any, error) {
	at := now(ctx)
	q := db.TableSub(visible(s, at, false, false), "visible").Select("pk")
	if ids != nil {
		q = q.WhereGroup(func(q *db.Query) *db.Query {
			return q.WhereLt("created", before).OrWhereGroup(func(q *db.Query) *db.Query {
				return q.WhereEq("created", before).WhereIn("id", ids)
			})
		})
	} else {
		q = q.WhereLe("created", before)
	}
	if category != "" {
		q = q.WhereEq("category", category)
	}
	var columns []string
	switch action {
	case "read":
		q = active(q.WhereNull("read_at"), at)
		columns = []string{"read_at", "seen_at"}
	case "seen":
		q = q.WhereNull("seen_at")
		columns = []string{"seen_at"}
	case "archive":
		q = q.WhereNull("archived_at")
		if onlyRead {
			q = q.WhereNotNull("read_at")
		}
		columns = []string{"archived_at"}
	default:
		return nil, invalidField("action", "unsupported bulk action")
	}
	err := write(ctx, func(ctx context.Context) error {
		pks, err := q.Pluck[int64](ctx, "pk")
		if err != nil {
			return err
		}
		for chunk := range slices.Chunk(pks, 500) {
			rows := make([]db.Values, 0, len(chunk))
			for _, pk := range chunk {
				row := db.Values{"item": pk, "owner": s.owner}
				for _, column := range columns {
					row[column] = at
				}
				rows = append(rows, row)
			}
			if _, err := db.Table("iun_state").Upsert(ctx, rows, []string{"item", "owner"}, columns); err != nil {
				return err
			}
		}

		return nil
	})
	if err != nil {
		return nil, err
	}
	var listed any
	if ids != nil {
		listed = ids
	}
	out := ordered{{"kind", action}, {"before", iso(time.Unix(before, 0))}, {"ids", listed}, {"category", stringOrNil(category)}}
	if action == "archive" {
		out = append(out, field{"onlyRead", onlyRead})
	}

	return out, nil
}

// changedItem is a personal row as a change by key committed it, or as it was just before it was
// retracted.
type changedItem struct {
	owner    string
	item     item
	revision int64
}

// keyChange is a change to the notifications stored under a key: a new message, a new result,
// or, when it holds neither, their retraction.
type keyChange struct {
	// update replaces the message.
	update *Message
	// result saves a result in place of the actions.
	result map[string]any
	// revert removes the result.
	revert bool
}

// kind returns the kind of the change: update, result or delete.
func (k keyChange) kind() string {
	switch {
	case k.update != nil:
		return "update"
	case k.result != nil || k.revert:
		return "result"
	default:
		return "delete"
	}
}

// changeByKey changes the personal notifications stored under a key or once key, for one owner or
// every owner, and returns what changed.
func changeByKey(ctx context.Context, owner, key string, change keyChange) ([]changedItem, error) {
	return writeValue(ctx, func(ctx context.Context) ([]changedItem, error) {
		q := personalRows().WhereEq("i.unique_key", key)
		if owner != "" {
			q = q.WhereEq("i.owner", owner)
		}
		rows, err := q.OrderBy("i.pk").Get[itemRow](ctx)
		if err != nil {
			return nil, err
		}
		changed := make([]changedItem, 0, len(rows))
		for _, row := range rows {
			it, err := row.item()
			if err != nil {
				return nil, err
			}
			switch change.kind() {
			case "update":
				it.message = it.message.withContent(*change.update)
				message, err := marshal(it.message)
				if err != nil {
					return nil, err
				}
				_, err = db.Table("iun_items").WhereEq("pk", it.pk).Update(ctx, db.Values{"message": string(message)})
				if err != nil {
					return nil, err
				}
			case "result":
				it.state.result = change.result
				if err := writeState(ctx, it.pk, *row.Owner, it.state); err != nil {
					return nil, err
				}
			default:
				if _, err := db.Table("iun_items").WhereEq("pk", it.pk).Delete(ctx); err != nil {
					return nil, err
				}
			}
			changed = append(changed, changedItem{owner: *row.Owner, item: it, revision: revision(ctx)})
		}

		return changed, nil
	})
}

// unsnoozeDue moves the personal notifications whose snooze ended by at back to the top of their
// inbox, unread, and returns them. Overlapping runs return each row once.
func unsnoozeDue(ctx context.Context, at int64) ([]changedItem, error) {
	return writeValue(ctx, func(ctx context.Context) ([]changedItem, error) {
		rows, err := personalRows().WhereNull("s.archived_at").WhereLe("s.snoozed_until", at).
			OrderBy("s.snoozed_until").OrderBy("i.pk").Get[itemRow](ctx)
		if err != nil {
			return nil, err
		}
		changed := make([]changedItem, 0, len(rows))
		for _, row := range rows {
			it, err := row.item()
			if err != nil {
				return nil, err
			}
			it.created = *it.state.snoozed
			it.state.read, it.state.seen, it.state.snoozed = nil, nil, nil
			if _, err := db.Table("iun_items").WhereEq("pk", it.pk).Update(ctx, db.Values{"created": it.created}); err != nil {
				return nil, err
			}
			if err := writeState(ctx, it.pk, *row.Owner, it.state); err != nil {
				return nil, err
			}
			changed = append(changed, changedItem{owner: *row.Owner, item: it, revision: revision(ctx)})
		}

		return changed, nil
	})
}

// prune deletes the announcements that expired by at, and the items created before olderThan
// unless it's zero, and returns how many it deleted.
func prune(ctx context.Context, at, olderThan int64) (int64, error) {
	return writeValue(ctx, func(ctx context.Context) (int64, error) {
		return db.Table("iun_items").WhereGroup(func(q *db.Query) *db.Query {
			q = q.WhereGroup(func(q *db.Query) *db.Query { return q.WhereNull("owner").WhereLe("expires", at) })
			if olderThan > 0 {
				q = q.OrWhereLt("created", olderThan)
			}

			return q
		}).Delete(ctx)
	})
}

// items returns every personal notification of a user, newest first, in every context, including
// archived and snoozed ones, as the frontend receives them.
func (c *center) items(ctx context.Context, user any) ([]map[string]any, error) {
	to, err := c.recipientOf(user)
	if err != nil {
		return nil, err
	}
	s, err := c.scopeOf(ctx, to)
	if err != nil {
		return nil, err
	}
	rows, err := visibleItems(s, now(ctx), true).WhereNotNull("owner").
		OrderByDesc("created").OrderByDesc("id").Get[itemRow](tables(ctx))
	if err != nil {
		return nil, err
	}
	items, err := rowsOf(rows)
	if err != nil {
		return nil, err
	}
	encoded, err := marshal(func() []ordered {
		list := make([]ordered, 0, len(items))
		for _, it := range items {
			list = append(list, it.serialize(s, revision(ctx)))
		}

		return list
	}())
	if err != nil {
		return nil, err
	}
	var decoded []map[string]any

	return decoded, json.Unmarshal(encoded, &decoded)
}
