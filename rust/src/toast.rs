//! Server-side toasts for the Inertia UI JavaScript client.
//!
//! Install [`ToastMiddleware::router`] around the application's Inertia adapter, inside its
//! session middleware. Handlers extract [`FlashedToasts`] and call [`Toast::flash`]. JSON and
//! empty responses can also send toasts explicitly with [`ToastHeader::add`].

use std::fmt;
use std::future::Future;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::extract::{FromRequestParts, Request};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use http::{HeaderMap, HeaderValue, StatusCode, request::Parts};
use serde::{Serialize, Serializer, ser::Error as _};
use serde_json::{Map, Value, json};
use uuid::Uuid;

/// The default Inertia flash key that carries toasts. It matches the frontend's `flashKey` default.
pub const DEFAULT_FLASH_KEY: &str = "inertiaui";
/// The session key used by `inertia::session::key::FLASH`.
pub const SESSION_FLASH_KEY: &str = "inertia.flash_data";
/// The header that carries toasts as a JSON array on responses. Inertia's HTTP client also
/// sends it on requests to say that it reads toasts from responses.
pub const TOASTS_HEADER: &str = "x-inertiaui-toasts";

/// Values for the `:name` placeholders of a translation key, keyed by placeholder name.
pub type Replacements = Map<String, Value>;

/// An invalid toast, toast action or inbox item. As a response, it becomes a 500 with the message.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ToastError {
    /// A type name that is neither built in nor lowercase letters, digits and dashes starting
    /// with a letter.
    #[error(
        "[{0}] is not a valid toast type. Use lowercase letters, digits, and dashes, with a letter first."
    )]
    InvalidType(String),
    /// A position name that matches no [`ToastPosition`].
    #[error("[{0}] is not a valid toast position.")]
    InvalidPosition(String),
    /// An action with neither a URL nor an event. Holds the action's label key.
    #[error("The toast action [{0}] needs a URL or an event.")]
    MissingTarget(String),
    /// An external or new-tab action that uses a method other than GET. Holds the action's label
    /// key.
    #[error("The toast action [{0}] may load an external URL or open a new tab only with GET.")]
    RequiresGet(String),
    /// A progress value that is NaN or infinite.
    #[error("Toast progress must be finite.")]
    InvalidProgress,
    /// A stored inbox item whose `toast`, `title` or `id` field is not a string.
    #[error("The localized inbox item needs a string field [{0}].")]
    InvalidInboxField(&'static str),
}

impl IntoResponse for ToastError {
    fn into_response(self) -> Response {
        (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()).into_response()
    }
}

/// A validated custom type name. Parse a string as [`ToastType`] to construct one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CustomToastType(String);

/// A built-in toast type or a custom one. Serializes as its name, such as `success`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum ToastType {
    /// The type used when none is given, such as by [`Toast::new`].
    #[default]
    Default,
    /// Confirms a completed action, such as a saved profile.
    Success,
    /// Neutral information, such as a new version being available.
    Info,
    /// A warning. By default, it stays open for at least eight seconds.
    Warning,
    /// A failure. By default, it stays open until the user dismisses it or a newer toast
    /// replaces it.
    Error,
    /// Work in progress. It shows a spinner and stays open until the user dismisses it or a newer
    /// toast replaces it.
    Loading,
    /// A custom type, such as `deployment`. It looks, lasts and queues like `default` unless the
    /// Toaster gives it an icon, label or component.
    Custom(CustomToastType),
}

impl ToastType {
    /// Return the name the frontend receives, such as `success` or a custom type's name.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Default => "default",
            Self::Success => "success",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Loading => "loading",
            Self::Custom(name) => &name.0,
        }
    }
}

impl FromStr for ToastType {
    type Err = ToastError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "default" => Self::Default,
            "success" => Self::Success,
            "info" => Self::Info,
            "warning" => Self::Warning,
            "error" => Self::Error,
            "loading" => Self::Loading,
            _ if name.starts_with(|c: char| c.is_ascii_lowercase())
                && name
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') =>
            {
                Self::Custom(CustomToastType(name.to_owned()))
            }
            _ => return Err(ToastError::InvalidType(name.to_owned())),
        })
    }
}

impl Serialize for ToastType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Where a toast shows on the screen, overriding the Toaster's position. Serializes in kebab case,
/// such as `top-left`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToastPosition {
    /// The top-left corner (`top-left`).
    TopLeft,
    /// Centered at the top (`top-center`).
    TopCenter,
    /// The top-right corner (`top-right`).
    TopRight,
    /// The bottom-left corner (`bottom-left`).
    BottomLeft,
    /// Centered at the bottom (`bottom-center`).
    BottomCenter,
    /// The bottom-right corner (`bottom-right`), the Toaster's default.
    BottomRight,
}

impl FromStr for ToastPosition {
    type Err = ToastError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "top-left" => Ok(Self::TopLeft),
            "top-center" => Ok(Self::TopCenter),
            "top-right" => Ok(Self::TopRight),
            "bottom-left" => Ok(Self::BottomLeft),
            "bottom-center" => Ok(Self::BottomCenter),
            "bottom-right" => Ok(Self::BottomRight),
            _ => Err(ToastError::InvalidPosition(name.to_owned())),
        }
    }
}

/// A literal or translation key with its own replacements. Strings are accepted directly by
/// all builders. The application translator receives both fields at delivery.
#[derive(Clone, Debug, PartialEq)]
pub struct ToastText {
    /// The literal text or translation key, which may contain `:name` placeholders.
    pub key: String,
    /// Values for the key's placeholders. Empty for plain strings.
    pub replacements: Replacements,
}

impl ToastText {
    /// Create a text from a key and the values for its placeholders.
    pub fn new(key: impl Into<String>, replacements: Replacements) -> Self {
        Self {
            key: key.into(),
            replacements,
        }
    }
}

/// Keep the key and its named replacements together until the recipient's translator runs.
pub fn translated<K: Into<String>, V: Into<Value>>(
    key: impl Into<String>,
    replacements: impl IntoIterator<Item = (K, V)>,
) -> ToastText {
    ToastText::new(
        key,
        replacements
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
    )
}

impl<T: Into<String>> From<T> for ToastText {
    fn from(key: T) -> Self {
        Self::new(key, Map::new())
    }
}

type Translator = dyn Fn(&str, &Replacements) -> String + Send + Sync;
type Configure = dyn Fn(Toast) -> Toast + Send + Sync;

/// Replace the `:name`, `:Name` and `:NAME` placeholders in a text as Laravel's translator does.
/// Without a catalog, Laravel uses the literal key and still replaces its placeholders.
pub(crate) fn replace_placeholders(key: &str, replacements: &Replacements) -> String {
    if replacements.is_empty() || !key.contains(':') {
        return key.to_owned();
    }

    fn ucfirst(s: &str) -> String {
        let mut chars = s.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
            .unwrap_or_default()
    }

    let mut tokens = Vec::new();
    for (name, value) in replacements {
        let value = match value {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(true) => "1".into(),
            Value::Bool(false) | Value::Null => String::new(),
            _ => continue,
        };
        tokens.push((format!(":{name}"), value.clone()));
        tokens.push((format!(":{}", ucfirst(name)), ucfirst(&value)));
        tokens.push((format!(":{}", name.to_uppercase()), value.to_uppercase()));
    }
    tokens.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    let mut output = String::new();
    let mut rest = key;
    while let Some(at) = rest.find(':') {
        output.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((token, value)) = tokens.iter().find(|(token, _)| rest.starts_with(token)) {
            output.push_str(value);
            rest = &rest[token.len()..];
        } else {
            output.push(':');
            rest = &rest[1..];
        }
    }
    output + rest
}

/// Configuration is scoped to an application or request, so parallel applications and tests can
/// use different defaults, translation catalogs and recorders.
#[derive(Clone)]
pub struct ToastConfig {
    /// The Inertia flash key that carries toasts. Defaults to [`DEFAULT_FLASH_KEY`]. The frontend's
    /// `flashKey` must match.
    pub flash_key: String,
    translator: Arc<Translator>,
    defaults: Vec<Arc<Configure>>,
    recorder: Option<ToastFake>,
}

impl fmt::Debug for ToastConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToastConfig")
            .field("flash_key", &self.flash_key)
            .field("defaults", &self.defaults.len())
            .field("recorder", &self.recorder.is_some())
            .finish_non_exhaustive()
    }
}

impl Default for ToastConfig {
    fn default() -> Self {
        Self {
            flash_key: DEFAULT_FLASH_KEY.into(),
            translator: Arc::new(replace_placeholders),
            defaults: Vec::new(),
            recorder: None,
        }
    }
}

impl ToastConfig {
    /// Set the Inertia flash key that carries toasts. Pass the same `flashKey` to the frontend.
    #[must_use]
    pub fn flash_key(mut self, key: impl Into<String>) -> Self {
        self.flash_key = key.into();
        self
    }

    /// Translate texts with a callback that takes the key and its replacements and returns the
    /// text. By default, the replacements are interpolated into the key.
    #[must_use]
    pub fn translator(
        mut self,
        translate: impl Fn(&str, &Replacements) -> String + Send + Sync + 'static,
    ) -> Self {
        self.translator = Arc::new(translate);
        self
    }

    /// Send every key as it is, without replacing its placeholders.
    #[must_use]
    pub fn without_translation(self) -> Self {
        self.translator(|key, _| key.to_owned())
    }

    /// Register a callback that configures every toast made with [`ToastConfig::make`].
    /// Callbacks run in the order they were registered.
    #[must_use]
    pub fn configure_using(
        mut self,
        configure: impl Fn(Toast) -> Toast + Send + Sync + 'static,
    ) -> Self {
        self.defaults.push(Arc::new(configure));
        self
    }

    /// Record a snapshot of every toast delivered with this configuration in `fake`.
    #[must_use]
    pub fn record_with(mut self, fake: ToastFake) -> Self {
        self.recorder = Some(fake);
        self
    }

    /// Apply the registered defaults in order before returning the new toast.
    pub fn make(&self, title: impl Into<ToastText>, kind: ToastType) -> Toast {
        self.defaults
            .iter()
            .fold(Toast::make(title, kind), |toast, configure| {
                configure(toast)
            })
    }

    fn translate(&self, text: &ToastText) -> String {
        (self.translator)(&text.key, &text.replacements)
    }

    fn record(&self, delivered: &Value) {
        if let Some(recorder) = &self.recorder {
            recorder
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(delivered.clone());
        }
    }
}

/// Snapshots of successfully delivered toasts, in delivery order.
#[derive(Clone, Debug, Default)]
pub struct ToastFake(Arc<Mutex<Vec<Value>>>);

impl ToastFake {
    /// Return the recorded toasts as the frontend receives them, in delivery order.
    pub fn flashed(&self) -> Vec<Value> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Assert that a delivered toast has this title, compared after translation.
    pub fn assert_flashed(&self, title: &str) {
        let sent = self.flashed();
        assert!(
            sent.iter().any(|t| t["title"] == title),
            "Expected toast [{title}]. Flashed: {sent:?}"
        );
    }

    /// Assert that no delivered toast has this title, compared after translation.
    pub fn assert_not_flashed(&self, title: &str) {
        let sent = self.flashed();
        assert!(
            !sent.iter().any(|t| t["title"] == title),
            "Unexpected toast [{title}]. Flashed: {sent:?}"
        );
    }

    /// Assert that no toast was delivered.
    pub fn assert_nothing_flashed(&self) {
        assert_eq!(
            self.flashed(),
            Vec::<Value>::new(),
            "Expected no flashed toasts"
        );
    }
}

/// A visit, an external link, or a browser event. Invalid action combinations return a
/// [`ToastError`] during serialization or delivery.
#[derive(Clone, Debug)]
pub struct ToastAction {
    /// The text of the button.
    pub label: ToastText,
    /// Tells screen reader users how to do the same without the toast, such as "Undo from the
    /// Trash page". `None` unless set with [`ToastAction::alt_text()`].
    pub alt_text: Option<ToastText>,
    /// What a notification shows in place of its actions once this action succeeds, such as
    /// "Approved". `None` unless set with [`ToastAction::result()`].
    pub result: Option<ToastText>,
    href: Option<String>,
    method: &'static str,
    data: Map<String, Value>,
    visit: Map<String, Value>,
    event: Option<String>,
    payload: Value,
    external: bool,
    new_tab: bool,
    keep_open: bool,
}

impl ToastAction {
    /// Create an action with this label. Give it a URL or an event before delivery.
    pub fn new(label: impl Into<ToastText>) -> Self {
        Self {
            label: label.into(),
            alt_text: None,
            result: None,
            href: None,
            method: "get",
            data: Map::new(),
            visit: Map::new(),
            event: None,
            payload: Value::Null,
            external: false,
            new_tab: false,
            keep_open: false,
        }
    }

    fn visit_with(mut self, method: &'static str, href: impl Into<String>) -> Self {
        self.method = method;
        self.href = Some(href.into());
        self.data.clear();
        self
    }

    /// Visit the URL with Inertia using GET, or load it in the browser after [`ToastAction::external()`].
    /// This clears any data set earlier.
    #[must_use]
    pub fn url(self, href: impl Into<String>) -> Self {
        self.visit_with("get", href)
    }
    /// Visit the URL with a POST request. This clears any data set earlier, so call
    /// [`ToastAction::data()`] afterwards.
    #[must_use]
    pub fn post(self, href: impl Into<String>) -> Self {
        self.visit_with("post", href)
    }
    /// Visit the URL with a PUT request. This clears any data set earlier, so call
    /// [`ToastAction::data()`] afterwards.
    #[must_use]
    pub fn put(self, href: impl Into<String>) -> Self {
        self.visit_with("put", href)
    }
    /// Visit the URL with a PATCH request. This clears any data set earlier, so call
    /// [`ToastAction::data()`] afterwards.
    #[must_use]
    pub fn patch(self, href: impl Into<String>) -> Self {
        self.visit_with("patch", href)
    }
    /// Visit the URL with a DELETE request. This clears any data set earlier, so call
    /// [`ToastAction::data()`] afterwards.
    #[must_use]
    pub fn delete(self, href: impl Into<String>) -> Self {
        self.visit_with("delete", href)
    }

    /// Set the data sent with the visit, replacing earlier data.
    #[must_use]
    pub fn data(mut self, data: Map<String, Value>) -> Self {
        self.data = data;
        self
    }
    /// Load the URL in the browser instead of visiting it with Inertia, such as for a download or
    /// another site. Requires GET.
    #[must_use]
    pub fn external(mut self) -> Self {
        self.external = true;
        self
    }
    /// Open the URL in a new tab. Requires GET.
    #[must_use]
    pub fn open_url_in_new_tab(mut self) -> Self {
        self.new_tab = true;
        self
    }
    /// Keep the toast open after the action ran.
    #[must_use]
    pub fn keep_open(mut self) -> Self {
        self.keep_open = true;
        self
    }

    /// Dispatch a `CustomEvent` with this name on `window`, with the payload as its `detail`.
    /// A `null` payload is left out.
    #[must_use]
    pub fn event(mut self, name: impl Into<String>, payload: impl Into<Value>) -> Self {
        self.event = Some(name.into());
        self.payload = payload.into();
        self
    }

    /// Set whether the Inertia visit preserves the scroll position, overriding its default.
    #[must_use]
    pub fn preserve_scroll(mut self, preserve: bool) -> Self {
        self.visit.insert("preserveScroll".into(), preserve.into());
        self
    }

    /// Set whether the Inertia visit preserves the page component's state, overriding its default.
    #[must_use]
    pub fn preserve_state(mut self, preserve: bool) -> Self {
        self.visit.insert("preserveState".into(), preserve.into());
        self
    }

    /// Reload only these props after the visit.
    #[must_use]
    pub fn only(mut self, props: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.visit.insert(
            "only".into(),
            Value::Array(props.into_iter().map(|p| Value::String(p.into())).collect()),
        );
        self
    }

    /// Set the alternative text for screen reader users. A toast whose actions all have one
    /// closes after its duration.
    #[must_use]
    pub fn alt_text(mut self, text: impl Into<ToastText>) -> Self {
        self.alt_text = Some(text.into());
        self
    }
    /// Set what a notification shows in place of its actions once this action succeeds. A toast
    /// that does not show a notification ignores it.
    #[must_use]
    pub fn result(mut self, text: impl Into<ToastText>) -> Self {
        self.result = Some(text.into());
        self
    }

    fn wire(&self, text: impl Fn(&ToastText) -> String) -> Result<Value, ToastError> {
        if self.href.is_none() && self.event.is_none() {
            return Err(ToastError::MissingTarget(self.label.key.clone()));
        }
        if (self.external || self.new_tab) && self.method != "get" {
            return Err(ToastError::RequiresGet(self.label.key.clone()));
        }

        let mut action = json!({ "label": text(&self.label) });
        if let Some(href) = &self.href {
            action["href"] = json!(href);
        }
        if self.method != "get" {
            action["method"] = json!(self.method);
        }
        if !self.data.is_empty() {
            action["data"] = json!(self.data);
        }
        if !self.visit.is_empty() {
            action["visit"] = json!(self.visit);
        }
        if self.external {
            action["external"] = true.into();
        }
        if self.new_tab {
            action["newTab"] = true.into();
        }
        if let Some(event) = &self.event {
            action["event"] = json!(event);
        }
        if !self.payload.is_null() {
            action["payload"] = self.payload.clone();
        }
        if self.keep_open {
            action["keepOpen"] = true.into();
        }
        if let Some(alt) = &self.alt_text {
            action["altText"] = text(alt).into();
        }
        if let Some(result) = &self.result {
            action["result"] = text(result).into();
        }
        Ok(action)
    }

    /// Keep untranslated keys and replacements for the inbox reader's locale.
    pub fn to_inbox(&self) -> Result<Value, ToastError> {
        let mut action = self.wire(|text| text.key.clone())?;
        let mut translate = Map::new();
        for (field, text) in [
            ("label", Some(&self.label)),
            ("altText", self.alt_text.as_ref()),
            ("result", self.result.as_ref()),
        ] {
            if let Some(text) = text {
                let replacements = if text.replacements.is_empty() {
                    json!([])
                } else {
                    json!(text.replacements)
                };
                translate.insert(field.into(), replacements);
            }
        }
        action["translate"] = Value::Object(translate);
        Ok(action)
    }
}

impl Serialize for ToastAction {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.wire(|text| replace_placeholders(&text.key, &text.replacements))
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }
}

impl<L: Into<ToastText>, U: Into<String>> From<(L, U)> for ToastAction {
    fn from((label, url): (L, U)) -> Self {
        Self::new(label).url(url)
    }
}

/// The UUID identifies an individual toast delivery. An optional application ID lets the
/// frontend replace a visible toast with a later one.
#[derive(Clone, Debug)]
pub struct Toast {
    /// A random v4 UUID, so the frontend shows each flashed toast once.
    pub uuid: Uuid,
    /// The toast type, sent as `type`.
    pub kind: ToastType,
    /// The title, translated at delivery.
    pub title: ToastText,
    /// The text below the title. `None` shows only the title.
    pub description: Option<ToastText>,
    /// The action buttons, in the order they show.
    pub actions: Vec<ToastAction>,
    /// How much of the work is done, from 0 to 1. `None` shows no progress bar.
    pub progress: Option<f64>,
    options: Map<String, Value>,
    data: Map<String, Value>,
}

impl Toast {
    /// Create a toast of the given type. This skips the configured defaults; use
    /// [`ToastConfig::make`] to apply them.
    pub fn make(title: impl Into<ToastText>, kind: ToastType) -> Self {
        Self {
            uuid: Uuid::new_v4(),
            kind,
            title: title.into(),
            description: None,
            actions: Vec::new(),
            progress: None,
            options: Map::new(),
            data: Map::new(),
        }
    }

    /// Create a toast of the default type, without the configured defaults.
    pub fn new(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Default)
    }
    /// Create a success toast, without the configured defaults.
    pub fn success(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Success)
    }
    /// Create an info toast, without the configured defaults.
    pub fn info(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Info)
    }
    /// Create a warning toast, without the configured defaults.
    pub fn warning(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Warning)
    }
    /// Create an error toast, without the configured defaults.
    pub fn error(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Error)
    }
    /// Create a loading toast, without the configured defaults. It shows a spinner and stays open
    /// until the user dismisses it or a newer toast replaces it.
    pub fn loading(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Loading)
    }

    /// Change the type, such as to a custom type parsed from its name.
    #[must_use]
    pub fn kind(mut self, kind: ToastType) -> Self {
        self.kind = kind;
        self
    }

    /// Set the text below the title.
    #[must_use]
    pub fn description(mut self, description: impl Into<ToastText>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Add an action button. A `(label, url)` tuple adds a button that visits the URL with Inertia.
    #[must_use]
    pub fn action(mut self, action: impl Into<ToastAction>) -> Self {
        self.actions.push(action.into());
        self
    }

    /// Replace the actions, including any added by the configured defaults.
    #[must_use]
    pub fn actions(mut self, actions: impl IntoIterator<Item = ToastAction>) -> Self {
        self.actions = actions.into_iter().collect();
        self
    }

    fn option(mut self, key: &str, value: Value) -> Self {
        self.options.insert(key.into(), value);
        self
    }

    fn clear_option(mut self, key: &str) -> Self {
        self.options.remove(key);
        self
    }

    /// Remove an ID inherited from the configured defaults.
    #[must_use]
    pub fn clear_id(self) -> Self {
        self.clear_option("id")
    }

    /// Use the icon for the toast type again, including after `without_icon()`.
    #[must_use]
    pub fn default_icon(self) -> Self {
        self.clear_option("icon")
    }

    /// Remove the image, such as one inherited from the configured defaults.
    #[must_use]
    pub fn clear_image(self) -> Self {
        self.clear_option("image")
    }
    /// Show the toast in the Toaster without a name again.
    #[must_use]
    pub fn clear_toaster(self) -> Self {
        self.clear_option("toaster")
    }

    /// Set an ID, so the toast replaces the open toast with the same ID instead of adding another.
    #[must_use]
    pub fn id(self, id: impl Into<String>) -> Self {
        self.option("id", Value::String(id.into()))
    }
    /// Close the toast after this many milliseconds. This replaces `persistent()`.
    #[must_use]
    pub fn duration(self, milliseconds: i64) -> Self {
        self.option("duration", milliseconds.into())
    }
    /// Keep the toast open until the user dismisses it. This replaces `duration()`.
    #[must_use]
    pub fn persistent(self) -> Self {
        self.option("duration", Value::Null)
    }
    /// Set the icon by name, from the Toaster's `icons` prop or an icon resolver.
    #[must_use]
    pub fn icon(self, name: impl Into<String>) -> Self {
        self.option("icon", Value::String(name.into()))
    }
    /// Show no icon. Use `default_icon()` to restore the type's icon.
    #[must_use]
    pub fn without_icon(self) -> Self {
        self.option("icon", false.into())
    }
    /// Show the image at this URL in place of the icon, such as an avatar. The frontend only shows
    /// relative, `http` and `https` URLs.
    #[must_use]
    pub fn image(self, url: impl Into<String>) -> Self {
        self.option("image", Value::String(url.into()))
    }
    /// Set whether the user may dismiss the toast. `false` removes the dismiss button, Escape and
    /// swiping.
    #[must_use]
    pub fn dismissible(self, dismissible: bool) -> Self {
        self.option("dismissible", dismissible.into())
    }
    /// Set the position on the screen, overriding the Toaster's position.
    #[must_use]
    pub fn position(self, position: ToastPosition) -> Self {
        self.option("position", json!(position))
    }
    /// Show the toast in the Toaster with this name.
    #[must_use]
    pub fn toaster(self, name: impl Into<String>) -> Self {
        self.option("toaster", Value::String(name.into()))
    }
    /// Show a progress bar from 0 to 1, or remove it with `None`. A value that is not finite
    /// fails at delivery with [`ToastError::InvalidProgress`].
    #[must_use]
    pub fn progress(mut self, progress: impl Into<Option<f64>>) -> Self {
        self.progress = progress.into();
        self
    }

    /// Add data for the component that renders the toast's type, sent as `data`. Fields with the
    /// same name replace earlier ones.
    #[must_use]
    pub fn with_data(mut self, data: impl IntoIterator<Item = (String, Value)>) -> Self {
        self.data.extend(data);
        self
    }

    /// Return the JSON the frontend receives, with texts translated by `config`. This does not
    /// apply `config`'s defaults or recorder. Fails on an invalid action or progress.
    pub fn to_value(&self, config: &ToastConfig) -> Result<Value, ToastError> {
        self.wire(|text| config.translate(text))
    }

    fn wire(&self, translate: impl Fn(&ToastText) -> String) -> Result<Value, ToastError> {
        let mut toast =
            json!({ "uuid": self.uuid, "type": self.kind, "title": translate(&self.title) });
        toast.as_object_mut().unwrap().extend(self.options.clone());
        if let Some(description) = &self.description {
            toast["description"] = translate(description).into();
        }
        if !self.actions.is_empty() {
            let actions = self
                .actions
                .iter()
                .map(|a| a.wire(&translate))
                .collect::<Result<Vec<_>, _>>()?;
            toast["actions"] = Value::Array(actions);
        }
        if !self.data.is_empty() {
            toast["data"] = json!(self.data);
        }
        if let Some(progress) = self.progress {
            toast["progress"] = serde_json::Number::from_f64(progress)
                .ok_or(ToastError::InvalidProgress)?
                .into();
        }
        Ok(toast)
    }

    /// Flash the toast for the next page, after the toasts flashed earlier. Without a session,
    /// this does nothing. Fails on an invalid action or progress.
    pub fn flash(&self, flashed: &FlashedToasts) -> Result<(), ToastError> {
        flashed.push(self)
    }
}

impl Serialize for Toast {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.wire(|text| replace_placeholders(&text.key, &text.replacements))
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }
}

impl<T: Into<String>> From<T> for Toast {
    fn from(title: T) -> Self {
        Self::new(title.into())
    }
}

/// Convenience methods for Axum page, redirect, JSON and empty responses.
pub trait ToastResponseExt: IntoResponse + Sized {
    /// Flash a toast and return the original page or redirect.
    fn toast(self, flashed: &FlashedToasts, toast: impl Into<Toast>) -> Result<Self, ToastError> {
        toast.into().flash(flashed)?;
        Ok(self)
    }

    /// Append toasts directly to the response header. This also works on stateless routes.
    fn with_toasts(
        self,
        toasts: impl IntoIterator<Item = impl Into<Toast>>,
    ) -> Result<Response, ToastError> {
        let mut response = self.into_response();
        ToastHeader::add(response.headers_mut(), toasts)?;
        Ok(response)
    }
}

impl<T: IntoResponse> ToastResponseExt for T {}

/// Read or append the raw JSON array consumed by `toast.fromHeaders` and Inertia's HTTP client.
#[derive(Debug)]
pub struct ToastHeader;

impl ToastHeader {
    /// The name of the header that carries the toasts, [`TOASTS_HEADER`].
    pub const NAME: &'static str = TOASTS_HEADER;

    /// Return the toasts in the header. A missing or malformed header gives an empty list, and
    /// entries that are not objects or arrays are skipped.
    pub fn get(headers: &HeaderMap) -> Vec<Value> {
        let value = headers
            .get(TOASTS_HEADER)
            .and_then(|h| serde_json::from_slice::<Value>(h.as_bytes()).ok());
        filter(value.as_ref())
    }

    /// Append toasts after the valid ones in the header, with the default [`ToastConfig`].
    /// On an invalid toast, return the error and leave the header unchanged.
    pub fn add(
        headers: &mut HeaderMap,
        toasts: impl IntoIterator<Item = impl Into<Toast>>,
    ) -> Result<(), ToastError> {
        Self::add_with(headers, toasts, &ToastConfig::default())
    }

    /// Append toasts after the valid ones in the header, translated and recorded with `config`.
    /// On an invalid toast, return the error and leave the header unchanged.
    pub fn add_with(
        headers: &mut HeaderMap,
        toasts: impl IntoIterator<Item = impl Into<Toast>>,
        config: &ToastConfig,
    ) -> Result<(), ToastError> {
        let values = toasts
            .into_iter()
            .map(|t| t.into().to_value(config))
            .collect::<Result<Vec<_>, _>>()?;
        Self::append(headers, &values);
        for value in &values {
            config.record(value);
        }
        Ok(())
    }

    fn append(headers: &mut HeaderMap, toasts: &[Value]) {
        if toasts.is_empty() {
            return;
        }
        let mut all = Self::get(headers);
        all.extend_from_slice(toasts);
        // HeaderValue::to_str and browser HTTP clients require printable ASCII. JSON already
        // escapes C0 controls. Escape DEL and every non-ASCII UTF-16 code unit as well.
        let json = serde_json::to_string(&all).expect("a JSON value serializes");
        let mut ascii = String::with_capacity(json.len());
        for c in json.chars() {
            if (' '..='~').contains(&c) {
                ascii.push(c);
            } else {
                use fmt::Write as _;
                for unit in c.encode_utf16(&mut [0; 2]) {
                    write!(ascii, "\\u{unit:04x}").expect("writing to a String");
                }
            }
        }
        headers.insert(
            TOASTS_HEADER,
            HeaderValue::from_bytes(ascii.as_bytes()).expect("printable ASCII JSON"),
        );
    }
}

fn filter(value: Option<&Value>) -> Vec<Value> {
    let keep = |toast: &&Value| toast.is_object() || toast.is_array();
    match value {
        Some(Value::Array(entries)) => entries.iter().filter(keep).cloned().collect(),
        // PHP decodes JSON objects as associative arrays and reindexes the filtered entries.
        Some(Value::Object(entries)) => entries.values().filter(keep).cloned().collect(),
        _ => vec![],
    }
}

/// Toasts visible during a request. Clones append to the same queue. Without a session, flashing
/// is a no-op, including for the recorder. Explicit response headers work without a session.
#[derive(Clone, Debug, Default)]
pub struct FlashedToasts {
    config: ToastConfig,
    queue: Option<Arc<Mutex<Queue>>>,
}

#[derive(Debug, Default)]
struct Queue {
    siblings: Map<String, Value>,
    incoming: Vec<Value>,
    added: Vec<Value>,
    replaced: bool,
}

impl Queue {
    fn changed(&self) -> bool {
        self.replaced || !self.added.is_empty()
    }

    /// The adapter may retain the incoming bag (redirect), expire it (JSON), or save native
    /// flash queued during the request. Include retained entries exactly once.
    fn list(&self, stored: &[Value]) -> Vec<Value> {
        if self.replaced {
            return self.added.clone();
        }
        let native = stored
            .strip_prefix(self.incoming.as_slice())
            .unwrap_or(stored);
        // A caller can pass bag() to native Inertia flash and append more toasts afterwards.
        let shared = native
            .iter()
            .zip(&self.added)
            .take_while(|(a, b)| a == b)
            .count();
        let mut toasts = self.incoming.clone();
        toasts.extend_from_slice(native);
        toasts.extend_from_slice(&self.added[shared..]);
        toasts
    }
}

impl FlashedToasts {
    /// Start a request with an empty or existing Inertia flash object.
    pub fn from_flash(config: ToastConfig, flash: &Value) -> Self {
        let mut siblings = flash
            .get(&config.flash_key)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let incoming = filter(siblings.remove("toasts").as_ref());
        Self {
            config,
            queue: Some(Arc::new(Mutex::new(Queue {
                incoming,
                siblings,
                ..Queue::default()
            }))),
        }
    }

    /// Form a complete namespace for Inertia's native `flash(key, value)` API, which replaces
    /// the entire value at its key. Pass this when flashing sibling fields directly to a page
    /// that also carries toasts, e.g. `page.flash("inertiaui", flashed.bag(fields))`.
    pub fn bag(&self, fields: impl IntoIterator<Item = (String, Value)>) -> Value {
        let (mut bag, toasts) = self
            .queue()
            .map(|q| (q.siblings.clone(), q.list(&[])))
            .unwrap_or_default();
        bag.extend(fields);
        if toasts.is_empty() {
            bag.remove("toasts");
        } else {
            bag.insert("toasts".into(), Value::Array(toasts));
        }
        Value::Object(bag)
    }

    /// Return the configuration this request's toasts are made, translated and recorded with.
    pub fn config(&self) -> &ToastConfig {
        &self.config
    }

    fn queue(&self) -> Option<MutexGuard<'_, Queue>> {
        self.queue
            .as_ref()
            .map(|queue| queue.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Return the toasts for the next page: those in the flash data when the request started,
    /// then those flashed during it. After [`FlashedToasts::put`], return that list instead.
    /// Without a session, return an empty list.
    pub fn get(&self) -> Vec<Value> {
        self.queue()
            .map(|queue| queue.list(&[]))
            .unwrap_or_default()
    }

    /// Replace the list, retaining the other fields of the configured flash bag.
    pub fn put(&self, toasts: Vec<Value>) {
        if let Some(mut queue) = self.queue() {
            queue.added = toasts
                .into_iter()
                .filter(|v| v.is_object() || v.is_array())
                .collect();
            queue.replaced = true;
        }
    }

    /// Translate and record the toast with the request's configuration, then queue it after the
    /// toasts flashed earlier. Without a session, this does nothing.
    pub fn push(&self, toast: &Toast) -> Result<(), ToastError> {
        if self.queue.is_some() {
            self.enqueue(toast.to_value(&self.config)?);
        }
        Ok(())
    }

    fn enqueue(&self, value: Value) {
        if let Some(mut queue) = self.queue() {
            self.config.record(&value);
            queue.added.push(value);
        }
    }

    /// Deliver using the same scope that localized the stored inbox item.
    pub fn flash_inbox(
        &self,
        item: &Value,
        scope: &crate::inbox::InboxScope,
    ) -> Result<(), ToastError> {
        self.flash_inbox_item(item, scope.translate.as_ref())
    }

    /// Flash the localized result of a committed inbox delivery to this request. The caller
    /// checks the recipient and delivery flags. The stored row ID also identifies the browser's
    /// real-time toast, including after a collapse. Only the implicit View link needs translation.
    pub fn flash_inbox_item(
        &self,
        item: &Value,
        translate: &dyn Fn(&str) -> String,
    ) -> Result<(), ToastError> {
        if self.queue.is_none() || item["toast"].is_null() {
            return Ok(());
        }
        let field =
            |key: &'static str| item[key].as_str().ok_or(ToastError::InvalidInboxField(key));
        let kind = field("toast")?.parse()?;
        let mut toast = self
            .config
            .make(field("title")?, kind)
            .id(format!("inertiaui-inbox-{}", field("id")?));
        toast.description = item["body"].as_str().map(Into::into);
        toast.actions.clear();
        // Inbox messages explicitly supply these options, including their absence.
        for (key, value) in [("icon", &item["icon"]), ("image", &item["actor"]["avatar"])] {
            if value.is_string() || (key == "icon" && value == &Value::Bool(false)) {
                toast.options.insert(key.to_owned(), value.clone());
            } else {
                toast.options.remove(key);
            }
        }

        let mut value = toast.wire(|text| text.key.clone())?;
        if let Some(actions) = item["actions"].as_array().filter(|a| !a.is_empty()) {
            value["actions"] = Value::Array(actions.clone());
        } else if let Some(url) = item["url"].as_str() {
            value["actions"] = json!([{
                "label": translate("View"), "href": url, "altText": translate("Also in your notifications.")
            }]);
        }
        self.enqueue(value);
        Ok(())
    }

    /// Return the toasts in the `toasts` field of the flash data's `key` namespace, skipping
    /// entries that are not objects or arrays.
    pub fn read_from(flash: &Value, key: &str) -> Vec<Value> {
        filter(flash.get(key).and_then(|bag| bag.get("toasts")))
    }

    /// Edit only the configured namespace. Empty lists remove the field and prune an empty bag.
    pub fn put_into(flash: &mut Value, key: &str, toasts: Vec<Value>) {
        if toasts.is_empty() {
            if let Some(root) = flash.as_object_mut() {
                if let Some(Value::Object(bag)) = root.get_mut(key) {
                    bag.remove("toasts");
                    if !bag.is_empty() {
                        return;
                    }
                }
                root.remove(key);
            }
            return;
        }

        if !flash.is_object() {
            *flash = json!({});
        }
        let bag = &mut flash[key];
        if !bag.is_object() {
            *bag = json!({});
        }
        bag["toasts"] = Value::Array(toasts);
    }
}

impl<S: Send + Sync> FromRequestParts<S> for FlashedToasts {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(parts.extensions.get::<Self>().cloned().unwrap_or_default())
    }
}

/// Axum integration for the request's existing session. The callbacks read and replace only
/// [`SESSION_FLASH_KEY`]. A replacement of `None` forgets that key. The underlying session
/// decides how it is persisted and isolated between clients.
///
/// For an Axum application using Inertia, read the session installed by the application's
/// session middleware. Both layers use the same session for each request.
///
/// ```
/// use axum::Router;
/// use inertia::{Config, Session, axum::{InertiaLayer, is_render}};
/// use inertiaui_notifications_core::toast::{ToastMiddleware, SESSION_FLASH_KEY};
///
/// fn with_toasts<S: Session + Clone>(routes: Router, config: Config) -> Router {
///     let inertia = InertiaLayer::new(config)
///         .session(|parts| parts.extensions.get::<S>().cloned());
///     let toasts = ToastMiddleware::new(
///         |session: S| async move { session.get(SESSION_FLASH_KEY).await },
///         |session: S, value| async move {
///             match value {
///                 Some(flash) => session.put(SESSION_FLASH_KEY, flash).await,
///                 None => session.forget(SESSION_FLASH_KEY).await,
///             }
///         },
///     );
///     toasts.router(routes, |routes| routes.layer(inertia), is_render)
/// }
/// # let _app = with_toasts::<inertia::session::ArraySession>(Router::new(), Config::new());
/// ```
pub struct ToastMiddleware<S, Read, Write> {
    config: ToastConfig,
    read: Read,
    write: Write,
    session: std::marker::PhantomData<fn() -> S>,
}

impl<S, Read, Write> fmt::Debug for ToastMiddleware<S, Read, Write> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToastMiddleware")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl<S, Read, Write, R, W> ToastMiddleware<S, Read, Write>
where
    S: Clone + Send + Sync + 'static,
    Read: Fn(S) -> R + Send + Sync + 'static,
    Write: Fn(S, Option<Value>) -> W + Send + Sync + 'static,
    R: Future<Output = Option<Value>> + Send,
    W: Future<Output = ()> + Send,
{
    /// Create the middleware from callbacks that read and replace the session's
    /// [`SESSION_FLASH_KEY`] value, with the default [`ToastConfig`].
    pub fn new(read: Read, write: Write) -> Self {
        Self {
            config: ToastConfig::default(),
            read,
            write,
            session: std::marker::PhantomData,
        }
    }

    /// Set the configuration for requests without a [`ToastConfig`] request extension.
    #[must_use]
    pub fn config(mut self, config: ToastConfig) -> Self {
        self.config = config;
        self
    }

    /// Mount the middleware around the application's usual Inertia adapter. The page-render
    /// predicate is `inertia::axum::is_render` when using `inertia-laravel-rust`.
    pub fn router<State, IsPage>(
        self,
        routes: Router<State>,
        wrap_inertia: impl FnOnce(Router<State>) -> Router<State>,
        is_page: IsPage,
    ) -> Router<State>
    where
        State: Clone + Send + Sync + 'static,
        IsPage: Fn(&Response) -> bool + Clone + Send + Sync + 'static,
    {
        let middleware = Arc::new(self);
        let inner = middleware.clone();
        let routes = routes.layer(middleware::from_fn(move |request: Request, next: Next| {
            let (inner, is_page) = (inner.clone(), is_page.clone());
            async move { inner.prepare_page(request, |r| next.run(r), is_page).await }
        }));
        wrap_inertia(routes).layer(middleware::from_fn(move |request: Request, next: Next| {
            let outer = middleware.clone();
            async move { outer.handle(request, |r| next.run(r)).await }
        }))
    }

    /// The inner step for middleware stacks composed by hand. Run immediately inside Inertia.
    pub async fn prepare_page<F: Future<Output = Response>>(
        &self,
        request: Request,
        next: impl FnOnce(Request) -> F,
        is_page: impl FnOnce(&Response) -> bool,
    ) -> Response {
        let session = request.extensions().get::<S>().cloned();
        let flashed = request.extensions().get::<FlashedToasts>().cloned();
        let mut response = next(request).await;
        if !is_page(&response) {
            return response;
        }
        if let (Some(s), Some(flashed)) = (session, flashed)
            && flashed.queue().is_some_and(|queue| queue.changed())
        {
            let mut flash = (self.read)(s.clone()).await.unwrap_or_default();
            let key = &flashed.config.flash_key;
            let stored = FlashedToasts::read_from(&flash, key);
            let list = flashed.queue().expect("session-backed queue").list(&stored);
            FlashedToasts::put_into(&mut flash, key, list);
            (self.write)(s, nonempty(flash)).await;
        }
        // The adapter preserves response extensions on HTML, SSR and JSON page renders.
        response.extensions_mut().insert(RenderedPage);
        response
    }

    /// The outer step for middleware stacks composed by hand. Run after the session starts and
    /// outside Inertia, so this sees version reloads, back redirects and fragment redirects.
    /// A ToastConfig request extension can supply the current request's locale and defaults.
    pub async fn handle<F: Future<Output = Response>>(
        &self,
        mut request: Request,
        next: impl FnOnce(Request) -> F,
    ) -> Response {
        let Some(session) = request.extensions().get::<S>().cloned() else {
            return next(request).await;
        };
        let accepts = request.headers().contains_key(TOASTS_HEADER);
        let config = request
            .extensions()
            .get::<ToastConfig>()
            .unwrap_or(&self.config)
            .clone();
        let before = (self.read)(session.clone()).await.unwrap_or_default();
        let flashed = FlashedToasts::from_flash(config, &before);
        request.extensions_mut().insert(flashed.clone());
        let mut response = next(request).await;

        if response.extensions_mut().remove::<RenderedPage>().is_some() {
            return response;
        }

        let inertia_redirect = response.headers().contains_key("x-inertia-location")
            || response.headers().contains_key("x-inertia-redirect");
        let navigation =
            inertia_redirect || matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308);
        let header = accepts
            && !response.status().is_redirection()
            && !inertia_redirect
            && !response.headers().contains_key("x-inertia");
        let changed = flashed.queue().expect("session-backed queue").changed();
        if !changed && !header && !navigation {
            return response;
        }

        let key = &flashed.config.flash_key;
        let mut flash = (self.read)(session.clone()).await.unwrap_or_default();
        let stored = FlashedToasts::read_from(&flash, key);
        let list = flashed.queue().expect("session-backed queue").list(&stored);
        if header {
            ToastHeader::append(response.headers_mut(), &list);
            // Do not reflash siblings that the adapter already aged out.
            if !stored.is_empty() {
                FlashedToasts::put_into(&mut flash, key, vec![]);
                (self.write)(session, nonempty(flash)).await;
            }
        } else if list != stored {
            if changed
                && !list.is_empty()
                && let Some(previous) = before.get(key).and_then(Value::as_object)
            {
                // Appending a toast carries the other fields in its namespace as PHP does.
                let mut bag = previous.clone();
                if let Some(Value::Object(saved)) = flash.get(key) {
                    bag.extend(saved.clone());
                }
                if !flash.is_object() {
                    flash = json!({});
                }
                flash[key] = Value::Object(bag);
            }
            FlashedToasts::put_into(&mut flash, key, list);
            (self.write)(session, nonempty(flash)).await;
        }
        response
    }
}

#[derive(Clone)]
struct RenderedPage;

fn nonempty(flash: Value) -> Option<Value> {
    flash
        .as_object()
        .is_some_and(|map| !map.is_empty())
        .then_some(flash)
}
