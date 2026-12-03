//! Toasts flashed to the current Laravel web request.

use inertiaui_notifications_core::toast::{
    FlashedToasts, Toast as CoreToast, ToastAction, ToastError, ToastPosition, ToastText, ToastType,
};
use laravel::context::Context;
use serde::Serialize;
use serde_json::Value;

tokio::task_local! {
    static FLASHED: Option<FlashedToasts>;
}

pub(super) async fn in_request<F: Future>(flashed: Option<FlashedToasts>, next: F) -> F::Output {
    FLASHED.scope(flashed, next).await
}

fn current() -> Option<FlashedToasts> {
    // The sync queue can run a job on the request's Tokio task.
    Context::current().filter(Context::is_request)?;
    FLASHED.try_with(Clone::clone).ok().flatten()
}

/// A toast that uses the current web request's defaults, translator, and session.
/// Outside a session-backed request, flashing is a no-op.
#[derive(Clone, Debug, Serialize)]
#[serde(transparent)]
pub struct Toast(CoreToast);

impl Toast {
    /// Create a toast of the given type with the current request's defaults. Outside a web
    /// request, the toast has no defaults.
    pub fn make(title: impl Into<ToastText>, kind: ToastType) -> Self {
        Self(match current() {
            Some(flashed) => flashed.config().make(title, kind),
            None => CoreToast::make(title, kind),
        })
    }

    /// Create a toast of the default type with the current request's defaults.
    pub fn new(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Default)
    }
    /// Create a success toast with the current request's defaults.
    pub fn success(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Success)
    }
    /// Create an info toast with the current request's defaults.
    pub fn info(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Info)
    }
    /// Create a warning toast with the current request's defaults.
    pub fn warning(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Warning)
    }
    /// Create an error toast with the current request's defaults.
    pub fn error(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Error)
    }
    /// Create a loading toast with the current request's defaults. It shows a spinner and stays
    /// open until the user dismisses it or a newer toast replaces it.
    pub fn loading(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Loading)
    }

    /// Change the type, such as to a custom type parsed from its name.
    #[must_use]
    pub fn kind(self, kind: ToastType) -> Self {
        Self(self.0.kind(kind))
    }

    /// Set the text below the title.
    #[must_use]
    pub fn description(self, description: impl Into<ToastText>) -> Self {
        Self(self.0.description(description))
    }

    /// Add an action button. A `(label, url)` tuple adds a button that visits the URL with Inertia.
    #[must_use]
    pub fn action(self, action: impl Into<ToastAction>) -> Self {
        Self(self.0.action(action))
    }

    /// Replace the actions, including any added by the configured defaults.
    #[must_use]
    pub fn actions(self, actions: impl IntoIterator<Item = ToastAction>) -> Self {
        Self(self.0.actions(actions))
    }

    /// Remove an ID inherited from the configured defaults.
    #[must_use]
    pub fn clear_id(self) -> Self {
        Self(self.0.clear_id())
    }

    /// Use the icon for the toast type again, including after `without_icon()`.
    #[must_use]
    pub fn default_icon(self) -> Self {
        Self(self.0.default_icon())
    }

    /// Remove the image, such as one inherited from the configured defaults.
    #[must_use]
    pub fn clear_image(self) -> Self {
        Self(self.0.clear_image())
    }

    /// Show the toast in the Toaster without a name again.
    #[must_use]
    pub fn clear_toaster(self) -> Self {
        Self(self.0.clear_toaster())
    }

    /// Set an ID, so the toast replaces the open toast with the same ID instead of adding another.
    #[must_use]
    pub fn id(self, id: impl Into<String>) -> Self {
        Self(self.0.id(id))
    }

    /// Close the toast after this many milliseconds. This replaces `persistent()`.
    #[must_use]
    pub fn duration(self, milliseconds: i64) -> Self {
        Self(self.0.duration(milliseconds))
    }

    /// Keep the toast open until the user dismisses it. This replaces `duration()`.
    #[must_use]
    pub fn persistent(self) -> Self {
        Self(self.0.persistent())
    }

    /// Set the icon by name, from the Toaster's `icons` prop or an icon resolver.
    #[must_use]
    pub fn icon(self, name: impl Into<String>) -> Self {
        Self(self.0.icon(name))
    }

    /// Show no icon. Use `default_icon()` to restore the type's icon.
    #[must_use]
    pub fn without_icon(self) -> Self {
        Self(self.0.without_icon())
    }

    /// Show the image at this URL in place of the icon, such as an avatar. The frontend only shows
    /// relative, `http` and `https` URLs.
    #[must_use]
    pub fn image(self, url: impl Into<String>) -> Self {
        Self(self.0.image(url))
    }

    /// Set whether the user may dismiss the toast. `false` removes the dismiss button, Escape and
    /// swiping.
    #[must_use]
    pub fn dismissible(self, dismissible: bool) -> Self {
        Self(self.0.dismissible(dismissible))
    }

    /// Set the position on the screen, overriding the Toaster's position.
    #[must_use]
    pub fn position(self, position: ToastPosition) -> Self {
        Self(self.0.position(position))
    }

    /// Show the toast in the Toaster with this name.
    #[must_use]
    pub fn toaster(self, name: impl Into<String>) -> Self {
        Self(self.0.toaster(name))
    }

    /// Show a progress bar from 0 to 1, or remove it with `None`. A value that is not finite
    /// fails at delivery with [`ToastError::InvalidProgress`].
    #[must_use]
    pub fn progress(self, progress: impl Into<Option<f64>>) -> Self {
        Self(self.0.progress(progress))
    }

    /// Add data for the component that renders the toast's type, sent as `data`. Fields with the
    /// same name replace earlier ones.
    #[must_use]
    pub fn with_data(self, data: impl IntoIterator<Item = (String, Value)>) -> Self {
        Self(self.0.with_data(data))
    }

    /// Flash through the active request's middleware. Invalid toast data returns an error.
    pub fn flash(&self) -> Result<(), ToastError> {
        if let Some(flashed) = current() {
            flashed.push(&self.0)?;
        }
        Ok(())
    }
}

impl From<Toast> for CoreToast {
    fn from(toast: Toast) -> Self {
        toast.0
    }
}
