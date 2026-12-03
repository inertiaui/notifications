//! The Web Push console commands, and the device cookie update after a login or logout.

use std::convert::Infallible;

use crate::NotificationCenter;
use crate::push::{DeliveryResult, PushPayload, Vapid};
use axum::extract::FromRequestParts;
use axum::http::{HeaderMap, header, request::Parts};
use laravel::console::{Console, command};
use laravel::container::Inject;
use laravel::http::{IntoResponse, Response};
use laravel::notification::Receives;
use url::Url;

use crate::{Inbox, InboxRoute, Recipient};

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

const NOT_ENABLED: &str = "Web Push is not enabled. Pass a center with `with_push` to \
    `Notifications::new`, as described in the Web Push guide.";

/// Generate a VAPID key pair, and print the environment assignments to store with the
/// application's secrets.
#[command("inertia-notifications:vapid")]
async fn vapid(
    /// The mailto: address or https:// URL where push services may reach you.
    #[arg(long)]
    subject: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    if !check_subject(&subject, console) {
        return Ok(1);
    }
    // Keep a pasted assignment literal, even for a contact URL with a shell metacharacter.
    let subject = if subject
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b":@./+_-".contains(&c))
    {
        subject
    } else {
        format!("'{}'", subject.replace('\'', "'\\''"))
    };
    let (public, private) = Vapid::generate_keys()?;
    console.line(format!(
        "VAPID_PUBLIC_KEY={public}\nVAPID_PRIVATE_KEY={private}\nVAPID_SUBJECT={subject}"
    ));
    Ok(0)
}

/// Check the setup of Web Push: the VAPID subject, the application URL, and the devices and
/// pushes in the database.
#[command("inertia-notifications:check-push")]
async fn check_push(
    center: Inject<NotificationCenter>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(push) = &center.push else {
        console.error(NOT_ENABLED);
        return Ok(1);
    };
    if !check_subject(push.config().vapid.subject(), console)
        || !check_origin(&center.config.origin, console)
    {
        return Ok(1);
    }
    let (total, rotated, expired, queued) = push.diagnostics().await?;
    console.success("The VAPID keys and subject are valid.");
    console.line(format!(
        "Application origin {}\nDevices {total} ({rotated} on an older key, {expired} expired)\nQueued pushes {queued}",
        center.config.origin.origin().ascii_serialization()
    ));
    Ok(0)
}

/// Send a test push to every subscribed device of a recipient, and show each push service's
/// answer.
#[command("inertia-notifications:test-push")]
async fn test_push(
    /// The recipient's kind, the morph name of its model, such as `user`.
    kind: String,
    /// The recipient's ID.
    id: String,
    center: Inject<NotificationCenter>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(push) = &center.push else {
        console.error(NOT_ENABLED);
        return Ok(1);
    };
    let origin = &center.config.origin;
    if !check_origin(origin, console) {
        return Ok(1);
    }
    let mut payload = PushPayload::new(
        laravel::str::uuid().to_string(),
        format!(
            "Test push from {}",
            origin.host_str().unwrap_or("the application")
        ),
        origin.as_str(),
    );
    payload.body = Some("Pushes reach this device. Click to open the application.".into());
    payload.icon = push.config().icon.clone();
    payload.timestamp = Some(jiff::Timestamp::now().as_millisecond());
    let results = push
        .send(&Recipient::new(kind, id).owner(), &payload)
        .await?;
    if results.is_empty() {
        console.error("This recipient has no subscribed devices.");
        return Ok(1);
    }
    Ok(report(&results, console))
}

/// Send the pushes that are due. Schedule this command to run every minute.
#[command("inertia-notifications:send-pushes")]
async fn send_pushes(
    /// The most pushes to send in this run.
    #[arg(long, default_value_t = 100)]
    limit: u32,
    center: Inject<NotificationCenter>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(push) = &center.push else {
        console.error(NOT_ENABLED);
        return Ok(1);
    };
    Ok(report(
        &push.deliver_due(&center.inbox, limit).await?,
        console,
    ))
}

/// Report whether a VAPID subject is a contact that push services accept, and warn about a
/// placeholder domain, which Apple may refuse.
fn check_subject(subject: &str, console: &mut Console) -> bool {
    const INVALID: &str = "Provide a mailto: address or https:// URL as the VAPID subject.";
    if subject.chars().any(|c| c.is_control() || c.is_whitespace()) {
        console.error("The VAPID subject must not contain whitespace or control characters.");
        return false;
    }
    let domain = Url::parse(subject).ok().and_then(|url| match url.scheme() {
        "mailto" => url
            .path()
            .split_once('@')
            .filter(|(name, host)| !name.is_empty() && !host.is_empty() && !host.contains('@'))
            .map(|(_, host)| host.to_ascii_lowercase()),
        "https" => url.host_str().map(str::to_ascii_lowercase),
        _ => None,
    });
    let Some(domain) = domain else {
        console.error(INVALID);
        return false;
    };
    if ["localhost", "example.com", "example.org", "example.net"]
        .iter()
        .any(|placeholder| domain == *placeholder || domain.ends_with(&format!(".{placeholder}")))
    {
        console.warn(
            "Apple may refuse a VAPID subject on a placeholder domain. Use your application's own domain.",
        );
    }
    true
}

/// Report whether pushes link to an HTTPS origin, or to a loopback origin in development.
fn check_origin(origin: &Url, console: &mut Console) -> bool {
    let loopback = match origin.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(host)) => host == "localhost" || host.ends_with(".localhost"),
        None => false,
    };
    if origin.scheme() == "https" || origin.scheme() == "http" && loopback {
        return true;
    }
    console.error(
        "Web Push needs an HTTPS `origin` in the center's configuration, or a loopback origin.",
    );
    false
}

/// Show each push service's answer, and return the exit status: 0 when every device accepted
/// its push.
fn report(results: &[DeliveryResult], console: &mut Console) -> u8 {
    for result in results {
        let status = result
            .status
            .map_or_else(|| "Not sent".to_owned(), |code| code.to_string());
        let reason = result
            .reason
            .as_deref()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>();
        console.line(format!("Device {}  {status} {reason}", result.device_id));
    }
    let accepted = results.iter().filter(|result| result.delivered()).count();
    console.line(format!(
        "{accepted}/{} devices accepted a push.",
        results.len()
    ));
    u8::from(accepted != results.len())
}
