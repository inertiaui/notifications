use super::*;
use crate::push::{DEVICE_COOKIE, WORKER_SCRIPT};

pub(crate) fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|part| part.trim().split_once('='))
        .find_map(|(name, value)| (name == DEVICE_COOKIE).then_some(value))
}

fn set_cookie(center: &NotificationCenter, hash: Option<&str>) -> HeaderValue {
    let signed = hash.and_then(|hash| center.sign_device(hash));
    let age = if signed.is_some() { 34560000 } else { 0 };
    let secure = if center.config.origin.scheme() == "https" {
        "; Secure"
    } else {
        ""
    };
    HeaderValue::from_str(&format!(
        "{DEVICE_COOKIE}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={age}{secure}",
        signed.unwrap_or_default()
    ))
    .expect("signed endpoint hashes are ASCII")
}

impl NotificationCenter {
    /// Apply at login and logout, before returning the response. Forward the returned Set-Cookie
    /// value so a device shared by two accounts stops receiving the previous account's pushes.
    pub async fn device_on_auth_change(
        &self,
        headers: &HeaderMap,
        user: Option<&Recipient>,
    ) -> Result<Option<HeaderValue>, CenterError> {
        let Some(service) = &self.push else {
            return Ok(None);
        };
        let Some(cookie) = cookie(headers) else {
            return Ok(None);
        };
        let Some(hash) = self.device_hash(Some(cookie)) else {
            return Ok(Some(set_cookie(self, None)));
        };
        let owner = user.map(Recipient::owner);
        let forget = service
            .forget_device_on_auth_change(hash, owner.as_deref())
            .await?;
        Ok(forget.then(|| set_cookie(self, None)))
    }

    /// Read the push device cookie from the request's `Cookie` headers. The value is not
    /// verified; pass it to `shared_prop` or `device_hash`, which check its signature.
    pub fn device_cookie(headers: &HeaderMap) -> Option<&str> {
        cookie(headers)
    }
}

pub(super) async fn subscribe(
    State(center): State<NotificationCenter>,
    user: Recipient,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, ApiError> {
    let service = center.push.as_ref().ok_or(ApiError::Missing)?;
    let req = parse(&headers, &bytes)?;
    let hash = service
        .subscribe(
            &user.owner(),
            center.device_hash(cookie(&headers)),
            req,
            headers
                .get(header::USER_AGENT)
                .and_then(|v| v.to_str().ok()),
        )
        .await?;
    Ok((
        [(header::SET_COOKIE, set_cookie(&center, hash.as_deref()))],
        Json(json!({"subscribed":hash.is_some()})),
    )
        .into_response())
}

#[derive(Deserialize)]
struct Unsubscribe {
    endpoint: String,
}

pub(super) async fn unsubscribe(
    State(center): State<NotificationCenter>,
    user: Recipient,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, ApiError> {
    let service = center.push.as_ref().ok_or(ApiError::Missing)?;
    let req: Unsubscribe = parse(&headers, &bytes)?;
    service.unsubscribe(&user.owner(), &req.endpoint).await?;
    Ok((
        [(header::SET_COOKIE, set_cookie(&center, None))],
        Json(json!({"subscribed":false})),
    )
        .into_response())
}

pub(super) async fn list(
    State(center): State<NotificationCenter>,
    user: Recipient,
    headers: HeaderMap,
) -> ApiResult {
    let service = center.push.as_ref().ok_or(ApiError::Missing)?;
    Ok(Json(
        json!({"devices":service.devices(&user.owner(),center.device_hash(cookie(&headers))).await?}),
    ))
}

pub(super) async fn remove(
    State(center): State<NotificationCenter>,
    user: Recipient,
    Path(params): Path<Params>,
    headers: HeaderMap,
) -> ApiResult {
    let service = center.push.as_ref().ok_or(ApiError::Missing)?;
    require_json(&headers)?;
    let id = params["device"]
        .parse::<i64>()
        .ok()
        .filter(|v| *v >= 0)
        .ok_or(ApiError::Missing)?;
    service.remove_device(&user.owner(), id).await?;
    Ok(Json(json!({"removed":true})))
}

pub(super) async fn worker(State(center): State<NotificationCenter>) -> Result<Response, ApiError> {
    center.push.as_ref().ok_or(ApiError::Missing)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        WORKER_SCRIPT,
    )
        .into_response())
}
