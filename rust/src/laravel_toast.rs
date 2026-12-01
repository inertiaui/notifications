//! Toasts flashed to the current Laravel web request.

use inertia_notifications::toast::{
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
    pub fn make(title: impl Into<ToastText>, kind: ToastType) -> Self {
        Self(match current() {
            Some(flashed) => flashed.config().make(title, kind),
            None => CoreToast::make(title, kind),
        })
    }

    pub fn new(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Default)
    }
    pub fn success(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Success)
    }
    pub fn info(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Info)
    }
    pub fn warning(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Warning)
    }
    pub fn error(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Error)
    }
    pub fn loading(title: impl Into<ToastText>) -> Self {
        Self::make(title, ToastType::Loading)
    }

    pub fn kind(self, kind: ToastType) -> Self {
        Self(self.0.kind(kind))
    }

    pub fn description(self, description: impl Into<ToastText>) -> Self {
        Self(self.0.description(description))
    }

    pub fn action(self, action: impl Into<ToastAction>) -> Self {
        Self(self.0.action(action))
    }

    pub fn actions(self, actions: impl IntoIterator<Item = ToastAction>) -> Self {
        Self(self.0.actions(actions))
    }

    pub fn clear_id(self) -> Self {
        Self(self.0.clear_id())
    }

    pub fn default_icon(self) -> Self {
        Self(self.0.default_icon())
    }

    pub fn clear_image(self) -> Self {
        Self(self.0.clear_image())
    }

    pub fn clear_toaster(self) -> Self {
        Self(self.0.clear_toaster())
    }

    pub fn id(self, id: impl Into<String>) -> Self {
        Self(self.0.id(id))
    }

    pub fn duration(self, milliseconds: i64) -> Self {
        Self(self.0.duration(milliseconds))
    }

    pub fn persistent(self) -> Self {
        Self(self.0.persistent())
    }

    pub fn icon(self, name: impl Into<String>) -> Self {
        Self(self.0.icon(name))
    }

    pub fn without_icon(self) -> Self {
        Self(self.0.without_icon())
    }

    pub fn image(self, url: impl Into<String>) -> Self {
        Self(self.0.image(url))
    }

    pub fn dismissible(self, dismissible: bool) -> Self {
        Self(self.0.dismissible(dismissible))
    }

    pub fn position(self, position: ToastPosition) -> Self {
        Self(self.0.position(position))
    }

    pub fn toaster(self, name: impl Into<String>) -> Self {
        Self(self.0.toaster(name))
    }

    pub fn progress(self, progress: impl Into<Option<f64>>) -> Self {
        Self(self.0.progress(progress))
    }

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
