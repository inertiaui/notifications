use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{MAX_PAYLOAD_BYTES, PushError, crypto::encode};

/// The saved payload of a push. Its tag stays stable across collapses and replacements.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PushPayload {
    pub id: String,
    pub title: String,
    pub body: Option<String>,
    pub navigate: String,
    pub tag: String,
    pub icon: Option<String>,
    pub lang: Option<String>,
    pub timestamp: Option<i64>,
    pub context: Option<String>,
}

impl PushPayload {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        navigate: impl Into<String>,
    ) -> Self {
        let id = id.into();
        Self {
            tag: format!("inertiaui-inbox-{id}"),
            id,
            title: title.into(),
            navigate: navigate.into(),
            body: None,
            icon: None,
            lang: None,
            timestamp: None,
            context: None,
        }
    }

    /// RFC 8030 permits at most 32 base64url characters in a Topic.
    pub fn topic(&self) -> String {
        encode(Md5::digest(self.id.as_bytes()))
    }

    fn envelope(&self, title: &str, body: Option<&str>) -> Value {
        let mut data = json!({"id": self.id});
        if let Some(context) = &self.context {
            data["context"] = json!(context);
        }
        let mut notification = json!({
            "title": title, "body": body, "navigate": self.navigate, "tag": self.tag,
            "icon": self.icon, "silent":false, "lang":self.lang, "dir":"auto",
            "timestamp":self.timestamp, "data":data
        });
        if let Some(fields) = notification.as_object_mut() {
            fields.retain(|_, v| !v.is_null());
        }
        json!({"web_push":8030,"notification":notification,"mutable":true})
    }

    pub fn to_json(&self) -> Result<String, PushError> {
        let mut title = self.title.clone();
        let mut body = self.body.clone();
        loop {
            let json = self.envelope(&title, body.as_deref()).to_string();
            if json.len() <= MAX_PAYLOAD_BYTES {
                return Ok(json);
            }
            let overflow = json.len() - MAX_PAYLOAD_BYTES;
            let shorten = |text: &str| {
                let limit = text.len().saturating_sub(overflow + '…'.len_utf8());
                let retained = text[..text.floor_char_boundary(limit)].trim_end();
                (!retained.is_empty()).then(|| format!("{retained}…"))
            };
            if let Some(text) = body.as_deref() {
                body = shorten(text);
            } else if !title.is_empty() {
                title = shorten(&title).unwrap_or_default();
            } else {
                return Err(PushError::PayloadTooLarge);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_the_existing_browser_fixture() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../tests/Fixtures/push.json")).unwrap();
        let notification = &fixture["notification"];
        let mut payload = PushPayload::new(
            notification["data"]["id"].as_str().unwrap(),
            "Invoice INV-7 paid",
            notification["navigate"].as_str().unwrap(),
        );
        payload.body = Some("Paid by card.".into());
        payload.icon = Some("https://acme.test/avatars/sophie.png".into());
        payload.lang = Some("en".into());
        payload.timestamp = Some(1794938400000);
        payload.context = Some("5e2800deb8d23927533bbbae89e7b58b".into());
        assert_eq!(
            serde_json::from_str::<Value>(&payload.to_json().unwrap()).unwrap(),
            fixture
        );
        assert_eq!(payload.topic().len(), 22);
    }

    #[test]
    fn limits_utf8_and_escaped_payloads_without_modifying_navigation() {
        let mut payload = PushPayload::new("one", "€".repeat(4000), "https://app.test/open");
        payload.body = Some("\"".repeat(3000));
        let raw = payload.to_json().unwrap();
        assert!(raw.len() <= MAX_PAYLOAD_BYTES);
        let json: Value = serde_json::from_str(&raw).unwrap();
        assert!(json["notification"]["body"].is_null());
        assert!(
            json["notification"]["title"]
                .as_str()
                .unwrap()
                .ends_with('…')
        );
        assert_eq!(json["notification"]["navigate"], "https://app.test/open");
        payload.navigate = "x".repeat(4000);
        assert!(matches!(payload.to_json(), Err(PushError::PayloadTooLarge)));
    }
}
