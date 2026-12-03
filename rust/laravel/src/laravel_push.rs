//! Reconcile the current browser's Web Push subscription after a successful authentication change.

use std::convert::Infallible;

use axum::extract::FromRequestParts;
use axum::http::{HeaderMap, header, request::Parts};
use inertiaui_notifications_core::NotificationCenter;
use laravel::http::{IntoResponse, Response};
use laravel::notification::Receives;

use crate::{Inbox, InboxRoute};

/// Extract this in a login or logout handler and pass its normal response to
/// `after_login` or `after_logout` once the session guard succeeds.
pub struct PushDevice {
    cookies: HeaderMap,
}

impl std::fmt::Debug for PushDevice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PushDevice")
            .field("cookies", &format_args!("[redacted]"))
            .finish()
    }
}

impl<S: Send + Sync> FromRequestParts<S> for PushDevice {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let mut cookies = HeaderMap::new();
        if NotificationCenter::device_cookie(&parts.headers).is_some() {
            for value in parts.headers.get_all(header::COOKIE) {
                cookies.append(header::COOKIE, value.clone());
            }
        }
        Ok(Self { cookies })
    }
}

impl PushDevice {
    /// Keep a device belonging to this user. Forget a shared browser's previous account.
    pub async fn after_login<U: Receives<Inbox>>(
        self,
        user: &U,
        response: impl IntoResponse,
    ) -> laravel::Result<Response> {
        self.finish(|| user.route(), response).await
    }

    /// Remove the signed-out browser's device and expire its cookie.
    pub async fn after_logout(self, response: impl IntoResponse) -> laravel::Result<Response> {
        self.finish(|| None, response).await
    }

    async fn finish(
        self,
        route: impl FnOnce() -> Option<InboxRoute>,
        response: impl IntoResponse,
    ) -> laravel::Result<Response> {
        let mut response = response.into_response();
        if self.cookies.is_empty() {
            return Ok(response);
        }
        let center = laravel::resolve::<NotificationCenter>().await?;
        if center.push.is_some()
            && let Some(cookie) = center
                .device_on_auth_change(&self.cookies, route().as_ref().map(|route| &route.0))
                .await?
        {
            response.headers_mut().append(header::SET_COOKIE, cookie);
        }
        Ok(response)
    }
}
