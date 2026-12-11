package notifications

import (
	"context"
	"encoding/json/v2"
	"errors"
	"fmt"
	"maps"
	"math"
	"net/http"
	"strings"
	"time"

	"go.laravel.com/inertia"
	"go.laravel.com/str"
	"go.laravel.com/web"
)

// ToastType is a built-in toast type, such as ToastSuccess, or the name of a custom one, such as
// "deployment". A custom name holds lowercase letters, digits and dashes, and starts with a
// letter. It looks, lasts and queues like ToastDefault unless the Toaster gives it an icon, label
// or component.
type ToastType string

// The built-in toast types.
const (
	// ToastDefault is the type of a toast made with NewToast.
	ToastDefault ToastType = "default"
	// ToastSuccess confirms a completed action, such as a saved profile.
	ToastSuccess ToastType = "success"
	// ToastInfo is neutral information, such as a new version being available.
	ToastInfo ToastType = "info"
	// ToastWarning is a warning. By default, it stays open for at least eight seconds.
	ToastWarning ToastType = "warning"
	// ToastError is a failure. By default, it stays open until the user dismisses it or a newer
	// toast replaces it.
	ToastError ToastType = "error"
	// ToastLoading is work in progress. It shows a spinner and stays open until the user dismisses
	// it or a newer toast replaces it.
	ToastLoading ToastType = "loading"
)

func (t ToastType) validate() error {
	name := string(t)
	valid := name != "" && name[0] >= 'a' && name[0] <= 'z'
	for _, c := range []byte(name) {
		valid = valid && (c >= 'a' && c <= 'z' || c >= '0' && c <= '9' || c == '-')
	}
	if !valid {
		return fmt.Errorf("notifications: %q isn't a valid toast type: use lowercase letters, digits and dashes, with a letter first", name)
	}

	return nil
}

// Position is where a toast shows on the screen, overriding the Toaster's position.
type Position string

// The toast positions.
const (
	// TopLeft is the top-left corner.
	TopLeft Position = "top-left"
	// TopCenter is centered at the top.
	TopCenter Position = "top-center"
	// TopRight is the top-right corner.
	TopRight Position = "top-right"
	// BottomLeft is the bottom-left corner.
	BottomLeft Position = "bottom-left"
	// BottomCenter is centered at the bottom.
	BottomCenter Position = "bottom-center"
	// BottomRight is the bottom-right corner, the Toaster's default.
	BottomRight Position = "bottom-right"
)

// text is a literal or a translation key with the values of its placeholders.
type text struct {
	key     string
	replace map[string]any
}

func textOf(key string, replace []map[string]any) text {
	merged := map[string]any{}
	for _, values := range replace {
		maps.Copy(merged, values)
	}

	return text{key: key, replace: merged}
}

// replacements returns the text's replacements as the inbox stores them: an empty JSON array, as
// Laravel PHP stores an empty array, or an object.
func (t text) replacements() any {
	if len(t.replace) == 0 {
		return []any{}
	}

	return t.replace
}

// Action is a toast or notification button that visits a URL with Inertia, loads a URL in the
// browser, or dispatches a browser event. Make one with NewAction:
//
//	notifications.NewAction("Undo").Post("/messages/7/restore")
type Action struct {
	label    text
	altText  *text
	result   *text
	href     string
	method   string
	data     map[string]any
	visit    map[string]any
	event    string
	payload  any
	external bool
	newTab   bool
	keepOpen bool
}

// NewAction returns an action with this label, or its translation key with the values of its
// placeholders. Give it a URL or an event before it's flashed or sent.
func NewAction(label string, replace ...map[string]any) *Action {
	return &Action{label: textOf(label, replace), method: "get"}
}

func (a *Action) visitWith(method, url string, data []map[string]any) *Action {
	a.method, a.href, a.data = method, url, nil
	for _, values := range data {
		if a.data == nil {
			a.data = map[string]any{}
		}
		maps.Copy(a.data, values)
	}

	return a
}

// URL visits the URL with Inertia using GET, or loads it in the browser after External.
func (a *Action) URL(url string) *Action {
	return a.visitWith("get", url, nil)
}

// Post visits the URL with a POST request, sending data with it.
func (a *Action) Post(url string, data ...map[string]any) *Action {
	return a.visitWith("post", url, data)
}

// Put visits the URL with a PUT request, sending data with it.
func (a *Action) Put(url string, data ...map[string]any) *Action {
	return a.visitWith("put", url, data)
}

// Patch visits the URL with a PATCH request, sending data with it.
func (a *Action) Patch(url string, data ...map[string]any) *Action {
	return a.visitWith("patch", url, data)
}

// Delete visits the URL with a DELETE request, sending data with it.
func (a *Action) Delete(url string, data ...map[string]any) *Action {
	return a.visitWith("delete", url, data)
}

// External loads the URL in the browser instead of visiting it with Inertia, such as for a
// download or another site. It needs GET. Without an argument, it does; pass false to visit the
// URL with Inertia again.
func (a *Action) External(enabled ...bool) *Action {
	a.external = flag(enabled)

	return a
}

// OpenURLInNewTab opens the URL in a new tab. It needs GET.
func (a *Action) OpenURLInNewTab(enabled ...bool) *Action {
	a.newTab = flag(enabled)

	return a
}

// KeepOpen keeps the toast open after the action ran.
func (a *Action) KeepOpen(enabled ...bool) *Action {
	a.keepOpen = flag(enabled)

	return a
}

// Event dispatches a CustomEvent with this name on window, with the payload as its detail. A nil
// payload is left out.
func (a *Action) Event(name string, payload any) *Action {
	a.event, a.payload = name, payload

	return a
}

// PreserveScroll sets whether the Inertia visit keeps the scroll position, overriding its default.
func (a *Action) PreserveScroll(enabled ...bool) *Action {
	return a.visitOption("preserveScroll", flag(enabled))
}

// PreserveState sets whether the Inertia visit keeps the page component's state, overriding its
// default.
func (a *Action) PreserveState(enabled ...bool) *Action {
	return a.visitOption("preserveState", flag(enabled))
}

// Only reloads only these props after the visit.
func (a *Action) Only(props ...string) *Action {
	return a.visitOption("only", props)
}

func (a *Action) visitOption(key string, value any) *Action {
	if a.visit == nil {
		a.visit = map[string]any{}
	}
	a.visit[key] = value

	return a
}

// AltText tells screen reader users how to do the same without the toast, such as "Undo from the
// Trash page". A toast whose actions all have one closes after its duration.
func (a *Action) AltText(text string, replace ...map[string]any) *Action {
	value := textOf(text, replace)
	a.altText = &value

	return a
}

// Result is what a notification shows in place of its actions once this action succeeds, such as
// "Approved". A toast that doesn't show a notification ignores it.
func (a *Action) Result(text string, replace ...map[string]any) *Action {
	value := textOf(text, replace)
	a.result = &value

	return a
}

func (a *Action) validate() error {
	if a.href == "" && a.event == "" {
		return fmt.Errorf("notifications: the toast action %q needs a URL or an event", a.label.key)
	}
	if (a.external || a.newTab) && a.method != "get" {
		return fmt.Errorf("notifications: the toast action %q may load an external URL or open a new tab only with GET", a.label.key)
	}

	return nil
}

// wire returns the action as the frontend receives it, with its texts passed through translate.
func (a *Action) wire(translate func(text) string) map[string]any {
	action := map[string]any{"label": translate(a.label)}
	if a.href != "" {
		action["href"] = a.href
	}
	if a.method != "get" {
		action["method"] = a.method
	}
	if len(a.data) > 0 {
		action["data"] = a.data
	}
	if len(a.visit) > 0 {
		action["visit"] = a.visit
	}
	if a.external {
		action["external"] = true
	}
	if a.newTab {
		action["newTab"] = true
	}
	if a.event != "" {
		action["event"] = a.event
	}
	if a.payload != nil {
		action["payload"] = a.payload
	}
	if a.keepOpen {
		action["keepOpen"] = true
	}
	if a.altText != nil {
		action["altText"] = translate(*a.altText)
	}
	if a.result != nil {
		action["result"] = translate(*a.result)
	}

	return action
}

// inbox returns the action as the inbox stores it: its untranslated texts, with their
// replacements under translate, for the reader's locale.
func (a *Action) inbox() map[string]any {
	action := a.wire(func(t text) string { return t.key })
	translate := map[string]any{"label": a.label.replacements()}
	if a.altText != nil {
		translate["altText"] = a.altText.replacements()
	}
	if a.result != nil {
		translate["result"] = a.result.replacements()
	}
	action["translate"] = translate

	return action
}

// actionFromInbox reads an action that inbox returned, or one in the frontend's form.
func actionFromInbox(stored map[string]any) (*Action, error) {
	label, _ := stored["label"].(string)
	translate, _ := stored["translate"].(map[string]any)
	textAt := func(field string) *text {
		key, ok := stored[field].(string)
		if !ok {
			return nil
		}
		replace, _ := translate[field].(map[string]any)

		return &text{key: key, replace: replace}
	}
	a := &Action{label: *cmpText(textAt("label"), label), altText: textAt("altText"), result: textAt("result"), method: "get"}
	a.href, _ = stored["href"].(string)
	if method, ok := stored["method"].(string); ok {
		a.method = method
	}
	a.data, _ = stored["data"].(map[string]any)
	a.visit, _ = stored["visit"].(map[string]any)
	a.event, _ = stored["event"].(string)
	a.payload = stored["payload"]
	a.external, _ = stored["external"].(bool)
	a.newTab, _ = stored["newTab"].(bool)
	a.keepOpen, _ = stored["keepOpen"].(bool)
	if label == "" {
		return nil, errors.New("the action has no label")
	}

	return a, nil
}

func cmpText(value *text, fallback string) *text {
	if value != nil {
		return value
	}

	return &text{key: fallback}
}

// flag reads a variadic boolean option: none means true, as a PHP method's default does.
func flag(enabled []bool) bool {
	return len(enabled) == 0 || enabled[0]
}

// Toast is a short message the Toaster shows, such as after a saved form. Make one with NewToast
// or a constructor for its type, then flash it for the next page:
//
//	notifications.Success("Profile saved").Flash(r)
//
//	return web.Back()
//
// The title, the description and the action texts may be translation keys with :name
// placeholders, which Flash translates with the application's Translate function.
type Toast struct {
	uuid  string
	kind  ToastType
	title text
	// changes are the options set on the toast, which Flash applies after the application's
	// toast defaults.
	changes []func(t *toastState)
}

// toastState is a toast with its options applied.
type toastState struct {
	kind        ToastType
	description *text
	actions     []*Action
	options     map[string]any
	data        map[string]any
	progress    *float64
}

// NewToast returns a toast of the default type with this title, or its translation key with the
// values of its placeholders.
func NewToast(title string, replace ...map[string]any) *Toast {
	return &Toast{uuid: str.UUID(), kind: ToastDefault, title: textOf(title, replace)}
}

// Success returns a success toast, which confirms a completed action.
func Success(title string, replace ...map[string]any) *Toast {
	return NewToast(title, replace...).Type(ToastSuccess)
}

// Info returns an info toast, with neutral information.
func Info(title string, replace ...map[string]any) *Toast {
	return NewToast(title, replace...).Type(ToastInfo)
}

// Warning returns a warning toast. By default, it stays open for at least eight seconds.
func Warning(title string, replace ...map[string]any) *Toast {
	return NewToast(title, replace...).Type(ToastWarning)
}

// Error returns an error toast. By default, it stays open until the user dismisses it or a newer
// toast replaces it.
func Error(title string, replace ...map[string]any) *Toast {
	return NewToast(title, replace...).Type(ToastError)
}

// Loading returns a loading toast. It shows a spinner and stays open until the user dismisses it
// or a newer toast replaces it.
func Loading(title string, replace ...map[string]any) *Toast {
	return NewToast(title, replace...).Type(ToastLoading)
}

func (t *Toast) change(change func(s *toastState)) *Toast {
	t.changes = append(t.changes, change)

	return t
}

func (t *Toast) option(key string, value any) *Toast {
	return t.change(func(s *toastState) { s.options[key] = value })
}

func (t *Toast) clear(key string) *Toast {
	return t.change(func(s *toastState) { delete(s.options, key) })
}

// Type changes the type, such as to a custom type like "deployment".
func (t *Toast) Type(kind ToastType) *Toast {
	return t.change(func(s *toastState) { s.kind = kind })
}

// Description sets the text below the title, or its translation key with the values of its
// placeholders. An empty description shows only the title.
func (t *Toast) Description(description string, replace ...map[string]any) *Toast {
	value := textOf(description, replace)

	return t.change(func(s *toastState) {
		s.description = nil
		if description != "" {
			s.description = &value
		}
	})
}

// Action adds an action button.
func (t *Toast) Action(action *Action) *Toast {
	return t.change(func(s *toastState) { s.actions = append(s.actions, action) })
}

// Actions replaces the action buttons, including any that the toast defaults added.
func (t *Toast) Actions(actions ...*Action) *Toast {
	return t.change(func(s *toastState) { s.actions = actions })
}

// ID sets an ID, so the toast replaces the open toast with the same ID instead of adding another.
// An empty ID removes one that the toast defaults set.
func (t *Toast) ID(id string) *Toast {
	if id == "" {
		return t.clear("id")
	}

	return t.option("id", id)
}

// Duration closes the toast after d, rounded down to milliseconds. It replaces Persistent.
func (t *Toast) Duration(d time.Duration) *Toast {
	return t.option("duration", d.Milliseconds())
}

// Persistent keeps the toast open until the user dismisses it. It replaces Duration.
func (t *Toast) Persistent() *Toast {
	return t.option("duration", nil)
}

// Icon sets the icon by name, from the Toaster's icons prop or an icon resolver. An empty name
// uses the icon of the toast's type again.
func (t *Toast) Icon(name string) *Toast {
	if name == "" {
		return t.clear("icon")
	}

	return t.option("icon", name)
}

// WithoutIcon shows no icon.
func (t *Toast) WithoutIcon() *Toast {
	return t.option("icon", false)
}

// Image shows the image at this URL in place of the icon, such as an avatar. The frontend only
// shows relative, http and https URLs. An empty URL removes the image.
func (t *Toast) Image(url string) *Toast {
	if url == "" {
		return t.clear("image")
	}

	return t.option("image", url)
}

// Dismissible sets whether the user may dismiss the toast. Without an argument, they may.
// Dismissible(false) removes the dismiss button, Escape and swiping.
func (t *Toast) Dismissible(enabled ...bool) *Toast {
	return t.option("dismissible", flag(enabled))
}

// Position sets where the toast shows, overriding the Toaster's position.
func (t *Toast) Position(position Position) *Toast {
	return t.option("position", position)
}

// Toaster shows the toast in the Toaster with this name. An empty name shows it in the Toaster
// without a name.
func (t *Toast) Toaster(name string) *Toast {
	if name == "" {
		return t.clear("toaster")
	}

	return t.option("toaster", name)
}

// Progress shows a progress bar, from 0 to 1.
func (t *Toast) Progress(progress float64) *Toast {
	return t.change(func(s *toastState) { s.progress = &progress })
}

// WithoutProgress removes the progress bar.
func (t *Toast) WithoutProgress() *Toast {
	return t.change(func(s *toastState) { s.progress = nil })
}

// With adds data for the component that renders the toast's type, which the frontend receives as
// data. Fields with the same name replace earlier ones.
func (t *Toast) With(data map[string]any) *Toast {
	return t.change(func(s *toastState) { maps.Copy(s.data, data) })
}

// state applies the toast defaults, then the toast's own options.
func (t *Toast) state(defaults func(t *Toast)) toastState {
	s := toastState{kind: t.kind, options: map[string]any{}, data: map[string]any{}}
	changes := t.changes
	if defaults != nil {
		base := &Toast{uuid: t.uuid, kind: t.kind, title: t.title}
		defaults(base)
		changes = append(base.changes, t.changes...)
	}
	for _, change := range changes {
		change(&s)
	}

	return s
}

// wire returns the toast as the frontend receives it, or an error for an invalid type, action or
// progress.
func (t *Toast) wire(defaults func(t *Toast), translate func(text) string) (map[string]any, error) {
	s := t.state(defaults)
	if err := s.kind.validate(); err != nil {
		return nil, err
	}
	toast := map[string]any{"uuid": t.uuid, "type": s.kind, "title": translate(t.title)}
	maps.Copy(toast, s.options)
	if s.description != nil {
		toast["description"] = translate(*s.description)
	}
	if len(s.actions) > 0 {
		actions := make([]any, 0, len(s.actions))
		for _, action := range s.actions {
			if err := action.validate(); err != nil {
				return nil, err
			}
			actions = append(actions, action.wire(translate))
		}
		toast["actions"] = actions
	}
	if len(s.data) > 0 {
		toast["data"] = s.data
	}
	if s.progress != nil {
		if math.IsNaN(*s.progress) || math.IsInf(*s.progress, 0) {
			return nil, errors.New("notifications: a toast's progress must be finite")
		}
		toast["progress"] = *s.progress
	}

	return toast, nil
}

// Flash flashes the toast for the next page, after the toasts flashed earlier in the request.
// Flash applies the application's toast defaults and translates the texts. Without a session,
// it does nothing.
//
// Flash panics on an invalid toast, such as an action without a URL or an event, as Laravel PHP
// throws.
func (t *Toast) Flash(r *web.Request) {
	if !r.HasSession() {
		return
	}
	c := centerOf(r)
	toast := c.toastValue(r, t)
	c.flashToasts(r, []map[string]any{toast})
}

// toastValue returns the toast as the frontend receives it, and records it for a toast fake.
func (c *center) toastValue(ctx context.Context, t *Toast) map[string]any {
	toast, err := t.wire(c.config.ToastDefaults, func(text text) string {
		return c.translate(ctx, text.key, text.replace)
	})
	if err != nil {
		panic(err)
	}

	return toast
}

// flashToasts adds toasts to the session's Inertia flash data, after the toasts flashed earlier,
// and keeps the other fields of the flash key.
func (c *center) flashToasts(r *web.Request, toasts []map[string]any) {
	bag := c.flashedBag(r)
	list, _ := bag["toasts"].([]any)
	for _, toast := range toasts {
		list = append(list, toast)
		c.toasts.Add(toast)
	}
	bag["toasts"] = list
	inertia.Flash(r, c.config.FlashKey, bag)
}

// flashedBag returns the fields flashed under the flash key, which the next page receives.
func (c *center) flashedBag(r *web.Request) map[string]any {
	flashed, _ := r.Session().Value[map[string]string](sessionFlashKey)
	bag := map[string]any{}
	if encoded, ok := flashed[c.config.FlashKey]; ok {
		_ = json.Unmarshal([]byte(encoded), &bag)
		if bag == nil {
			bag = map[string]any{}
		}
	}

	return bag
}

// pullFlashedToasts removes the flashed toasts from the session and returns them, and removes the
// flash key once nothing else is flashed under it.
func (c *center) pullFlashedToasts(r *web.Request) []any {
	s := r.Session()
	flashed, _ := s.Value[map[string]string](sessionFlashKey)
	encoded, ok := flashed[c.config.FlashKey]
	if !ok {
		return nil
	}
	var bag map[string]any
	_ = json.Unmarshal([]byte(encoded), &bag)
	toasts := validToasts(bag["toasts"])
	if len(toasts) == 0 {
		return nil
	}
	delete(bag, "toasts")
	if len(bag) == 0 {
		delete(flashed, c.config.FlashKey)
		if len(flashed) == 0 {
			s.Forget(sessionFlashKey)

			return toasts
		}
		s.Flash(sessionFlashKey, flashed)

		return toasts
	}
	inertia.Flash(r, c.config.FlashKey, bag)

	return toasts
}

// validToasts returns the entries of a toast list that are objects or arrays, as the frontend
// reads them. Like PHP, it reads the values of a JSON object as a list.
func validToasts(value any) []any {
	var entries []any
	switch value := value.(type) {
	case []any:
		entries = value
	case map[string]any:
		for _, key := range sortedKeys(value) {
			entries = append(entries, value[key])
		}
	}
	valid := entries[:0:0]
	for _, entry := range entries {
		switch entry.(type) {
		case map[string]any, []any:
			valid = append(valid, entry)
		}
	}

	return valid
}

// WithToasts adds toasts to the X-InertiaUI-Toasts header of a response, after the toasts the
// header already holds. The frontend shows them when the response reaches Inertia's HTTP client
// or a fetch call that passes its headers to toast.fromHeaders. It works without a session:
//
//	return notifications.WithToasts(r, web.JSON(map[string]bool{"copied": true}),
//		notifications.Success("Copied"),
//	)
//
// WithToasts panics on an invalid toast, as Flash does.
func WithToasts(r *web.Request, res *web.Response, toasts ...*Toast) *web.Response {
	c := centerOf(r)
	values := make([]any, 0, len(toasts))
	for _, toast := range toasts {
		value := c.toastValue(r, toast)
		c.toasts.Add(value)
		values = append(values, value)
	}
	appendToastHeader(res, values)

	return res
}

// ToastsInHeader returns the toasts in a response's X-InertiaUI-Toasts header. A missing or
// malformed header gives none.
func ToastsInHeader(header http.Header) []map[string]any {
	var decoded any
	_ = json.Unmarshal([]byte(header.Get(HeaderToasts)), &decoded)
	var toasts []map[string]any
	for _, toast := range validToasts(decoded) {
		if toast, ok := toast.(map[string]any); ok {
			toasts = append(toasts, toast)
		}
	}

	return toasts
}

// appendToastHeader appends toasts to the header, after the valid toasts in it. Headers must be
// printable ASCII, so the JSON escapes every other character.
func appendToastHeader(res *web.Response, toasts []any) {
	if len(toasts) == 0 {
		return
	}
	var existing any
	_ = json.Unmarshal([]byte(res.Header.Get(HeaderToasts)), &existing)
	all := append(validToasts(existing), toasts...)
	encoded, err := json.Marshal(all, json.Deterministic(true))
	if err != nil {
		panic(fmt.Sprintf("notifications: the toasts can't encode as JSON: %v", err))
	}
	var ascii strings.Builder
	for _, r := range string(encoded) {
		if r >= ' ' && r <= '~' {
			ascii.WriteRune(r)

			continue
		}
		var units [2]uint16
		n := 1
		if r > 0xFFFF {
			r -= 0x10000
			units[0], units[1], n = uint16(0xD800+(r>>10)), uint16(0xDC00+(r&0x3FF)), 2
		} else {
			units[0] = uint16(r)
		}
		for _, unit := range units[:n] {
			fmt.Fprintf(&ascii, `\u%04x`, unit)
		}
	}
	res.Header.Set(HeaderToasts, ascii.String())
}

// toastMiddleware moves the toasts flashed during a request into the response's
// X-InertiaUI-Toasts header when the request asked for them and the response isn't a page or a
// redirect, such as a JSON endpoint that Inertia's HTTP client calls.
type toastMiddleware struct{}

func (toastMiddleware) Handle(r *web.Request, next web.Next) *web.Response {
	if !r.HasSession() {
		return next(r)
	}
	r = r.WithContext(context.WithValue(r.Context(), requestKey{}, r))
	res := next(r)
	_, accepts := r.Header[http.CanonicalHeaderKey(HeaderToasts)]
	if !accepts || res.Status >= 300 && res.Status < 400 || res.Header.Get("X-Inertia") != "" ||
		res.Header.Get("X-Inertia-Location") != "" || res.Header.Get("X-Inertia-Redirect") != "" {
		return res
	}
	c, ok := lookupCenter(r)
	if !ok {
		return res
	}
	appendToastHeader(res, c.pullFlashedToasts(r))

	return res
}

// requestKey holds the request in its context, so an inbox delivery during the request can flash
// its toast.
type requestKey struct{}
