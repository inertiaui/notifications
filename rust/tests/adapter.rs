use inertiaui_notifications::{InboxRoute, Recipient};
use serde_json::json;
use std::sync::Arc;

#[test]
fn queued_inbox_routes_preserve_preference_category_visibility() {
    let mut recipient = Recipient::new("User", 42);
    recipient.locale = Some("nl".into());
    recipient.translate = Arc::new(|text| format!("translated {text}"));
    let route = InboxRoute(recipient).context("team:7").audience("staff");
    assert_eq!(route.0.preference_categories, None);

    for original in [
        route.clone(),
        route.clone().preference_categories(Vec::<String>::new()),
        route.preference_categories(["billing", "comments", "billing", "unknown"]),
    ] {
        let encoded = serde_json::to_value(&original).unwrap();
        assert!(encoded.get("preference_categories").is_some());
        let queued: InboxRoute = serde_json::from_value(encoded.clone()).unwrap();
        assert_eq!(
            queued.0.preference_categories,
            original.0.preference_categories
        );
        assert_eq!(queued.0.owner(), original.0.owner());
        assert_eq!(queued.0.context.as_deref(), Some("team:7"));
        assert_eq!(queued.0.audiences, ["staff"]);
        assert_eq!(queued.0.locale.as_deref(), Some("nl"));
        assert_eq!((queued.0.translate)("Comments"), "Comments");
        assert_eq!(serde_json::to_value(queued).unwrap(), encoded);
    }
}

#[test]
fn older_queued_inbox_routes_show_all_preference_categories() {
    let queued: InboxRoute = serde_json::from_value(json!({
        "kind": "User",
        "id": "42",
        "context": "team:7",
        "audiences": ["staff"],
        "broadcast_channel": null,
        "locale": "nl"
    }))
    .unwrap();
    assert_eq!(queued.0.preference_categories, None);
    assert_eq!(queued.0.context.as_deref(), Some("team:7"));
    assert_eq!(queued.0.audiences, ["staff"]);
    assert_eq!((queued.0.translate)("Comments"), "Comments");
}
