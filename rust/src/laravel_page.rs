use std::marker::PhantomData;

use axum::{extract::FromRequestParts, http::request::Parts};
use inertiaui_notifications_core::inbox::{InboxPage as CursorPage, ListOptions};
use inertiaui_notifications_core::{CenterError, NotificationCenter, Recipient};
use laravel::auth::{Authenticatable, Authenticated};
use laravel::container::Inject;
use laravel::http::Query;
use laravel::inertia::{self, IntoProps, Prop, Props, ProvidesScrollMetadata, ScrollMetadata};
use laravel::notification::Receives;
use serde::Serialize;

use crate::Inbox;

/// The authenticated recipient's notification list, ready for `inertia::render`.
/// The `notifications` scroll prop loads only when Inertia requests it. `filter` and
/// `category` describe the active view. Call `props()` to include other application props.
pub struct InboxPage<U> {
    center: Inject<NotificationCenter>,
    recipient: Recipient,
    options: ListOptions,
    user: PhantomData<fn() -> U>,
}

impl<U> std::fmt::Debug for InboxPage<U> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InboxPage")
            .field("center", &self.center)
            .field("recipient", &self.recipient)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

#[laravel::query]
struct InboxQuery {
    filter: Option<String>,
    category: Option<String>,
    cursor: Option<String>,
}

impl<U: Authenticatable + Receives<Inbox>, S: Send + Sync> FromRequestParts<S> for InboxPage<U> {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> laravel::Result<Self> {
        let user = Authenticated::<U>::from_request_parts(parts, state).await?;
        let recipient = user.route().ok_or_else(|| laravel::abort(403))?.0;
        let center = laravel::resolve::<NotificationCenter>().await?;
        let Query(query) = Query::<InboxQuery>::from_request_parts(parts, state).await?;
        let options = ListOptions::from_query(
            &center.config,
            query.filter.as_deref().unwrap_or("all"),
            query.category,
            query.cursor,
        );
        Ok(Self {
            center,
            recipient,
            options,
            user: PhantomData,
        })
    }
}

impl<U> InboxPage<U> {
    /// Override the configured page size for this route (1 to 100 notifications).
    #[must_use]
    pub fn per_page(mut self, count: u32) -> Self {
        self.options.per_page = count;
        self
    }

    /// Return the `filter`, `category` and `notifications` props, so the route can add its own.
    pub fn props(self) -> Props {
        let Self {
            center,
            recipient,
            options,
            ..
        } = self;
        Props::new()
            .with("filter", options.filter.clone())
            .with("category", options.category.clone())
            .with(
                "notifications",
                inertia::scroll_with(move || async move {
                    let scope = center.scope(&recipient).await?;
                    Ok::<_, CenterError>(ScrollPage(center.inbox.paginate(&scope, &options).await?))
                }),
            )
    }
}

impl<U> IntoProps for InboxPage<U> {
    fn into_props(self) -> Result<Props, inertia_adapter::PropError> {
        Ok(self.props())
    }
}

#[derive(Serialize)]
#[serde(transparent)]
struct ScrollPage(CursorPage);

impl ProvidesScrollMetadata for ScrollPage {
    fn scroll_metadata(&self) -> ScrollMetadata {
        ScrollMetadata::cursors(
            "cursor",
            self.0.previous_cursor.clone(),
            self.0.next_cursor.clone(),
            self.0.current_cursor.clone(),
        )
    }
}

/// Render a cursor page from `center.inbox.paginate(...)` as an Inertia scroll prop.
pub fn scroll(page: CursorPage) -> Prop {
    inertia::scroll(ScrollPage(page))
}
