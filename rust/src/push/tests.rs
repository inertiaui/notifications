use std::sync::Mutex;

use super::*;

struct Recorder(Mutex<Vec<String>>);

impl PushTransport for Recorder {
    fn post(&self, request: PushRequest) -> PushFuture<'_> {
        Box::pin(async move {
            assert!(request.authorization.starts_with("vapid t="));
            assert_eq!(request.ttl, 86400);
            assert!(request.body.len() > 86);
            let path = request.endpoint.path().to_owned();
            self.0.lock().unwrap().push(path.clone());
            Ok(PushResponse {
                status: if path == "/gone" { 410 } else { 201 },
                reason: None,
            })
        })
    }
}

fn config() -> PushConfig {
    let (public, private) = Vapid::generate_keys().unwrap();
    PushConfig::new(&public, &private, "mailto:push@acme.test").unwrap()
}
fn subscribe(path: &str) -> SubscribeRequest {
    SubscribeRequest{
        endpoint:format!("https://fcm.googleapis.com/{path}"),
        expiration_time:None, refresh:false, keys:SubscriptionKeys {
            p256dh:"BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(),
            auth:"BTBZMqHH6r4Tts7J_aSIgg".into(),
        }
    }
}

async fn service() -> (PushService, Arc<Recorder>) {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect(":memory:")
        .await
        .unwrap();
    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let push = PushService::with_transport(pool, config(), recorder.clone());
    push.migrate().await.unwrap();
    (push, recorder)
}

#[test]
fn accepts_only_configured_hosts_and_valid_keys() {
    let cfg = config();
    for url in [
        "https://updates.push.services.mozilla.com/foo",
        "https://sub.a.push.apple.com/p",
        "https://fcm.googleapis.com/p",
    ] {
        assert!(cfg.endpoint(url).is_ok(), "{url}");
    }
    for url in [
        "http://fcm.googleapis.com/p",
        "https://push.apple.com/p",
        "https://fcm.googleapis.com.attacker.test/p",
        "https://a.push.apple.com@localhost/p",
        "https://name@fcm.googleapis.com/p",
        "https://notpush.apple.com/p",
    ] {
        assert!(cfg.endpoint(url).is_err(), "{url}");
    }
    let mut r = subscribe("bad");
    r.keys.p256dh = crypto::encode([4; 65]);
    assert!(matches!(
        r.validate(&cfg),
        Err(PushError::Validation("keys.p256dh", _))
    ));
    let mut r = subscribe("padded");
    r.keys.auth = " BTBZMqHH6r4Tts7J/aSIgg==\n".into();
    assert!(r.validate(&cfg).is_ok());
    r.expiration_time = Some(253402214400000);
    assert!(matches!(
        r.validate(&cfg),
        Err(PushError::Validation("expirationTime", _))
    ));
}

#[tokio::test]
async fn subscriptions_transfer_rotate_expire_and_refresh_without_resurrecting_devices() {
    let (push, _) = service().await;
    let hash = push
        .subscribe(
            "first",
            None,
            subscribe("one"),
            Some("Chrome/100 Macintosh"),
        )
        .await
        .unwrap()
        .unwrap();
    assert!(push.subscribed("first", Some(&hash)).await.unwrap());
    let hash = push
        .subscribe("second", None, subscribe("one"), None)
        .await
        .unwrap()
        .unwrap();
    assert!(!push.subscribed("first", Some(&hash)).await.unwrap());
    push.unsubscribe("first", "https://fcm.googleapis.com/one")
        .await
        .unwrap();
    let new_hash = push
        .subscribe(
            "second",
            Some(&hash),
            subscribe("two"),
            Some("FxiOS/1 iPhone"),
        )
        .await
        .unwrap()
        .unwrap();
    let devices = push.devices("second", Some(&new_hash)).await.unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(
        (devices[0].browser, devices[0].platform, devices[0].current),
        (Some("Firefox"), Some("iOS"), true)
    );
    assert!(
        !push
            .forget_device_on_auth_change(&new_hash, Some("second"))
            .await
            .unwrap()
    );
    push.remove_device("first", devices[0].id).await.unwrap();
    assert!(push.subscribed("second", Some(&new_hash)).await.unwrap());
    push.remove_device("second", devices[0].id).await.unwrap();
    let mut refresh = subscribe("two");
    refresh.refresh = true;
    assert!(
        push.subscribe("second", Some(&new_hash), refresh, None)
            .await
            .unwrap()
            .is_none()
    );
    assert!(push.devices("second", None).await.unwrap().is_empty());

    for i in 0..21 {
        push.subscribe("first", None, subscribe(&i.to_string()), None)
            .await
            .unwrap();
    }
    assert_eq!(push.devices("first", None).await.unwrap().len(), 20);
    assert!(
        !push
            .subscribed("first", Some(&fingerprint(b"https://fcm.googleapis.com/0")))
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn removes_expired_and_gone_devices_keeps_unlisted_and_rotated_subscriptions() {
    let (push, recorder) = service().await;
    let mut expired = subscribe("expired");
    expired.expiration_time = Some(0);
    for req in [expired, subscribe("gone"), subscribe("ok")] {
        push.subscribe("owner", None, req, None).await.unwrap();
    }
    let payload = PushPayload::new("one", "Title", "https://acme.test/open");
    let results = push.send("owner", &payload).await.unwrap();
    assert_eq!(results.iter().filter(|r| r.removed).count(), 2);
    assert_eq!(results.iter().filter(|r| r.delivered()).count(), 1);
    assert_eq!(recorder.0.lock().unwrap().len(), 2);
    assert_eq!(push.devices("owner", None).await.unwrap().len(), 1);

    let rotated = PushService::with_transport(push.pool.clone(), config(), recorder.clone());
    let results = rotated.send("owner", &payload).await.unwrap();
    assert!(!results[0].delivered() && !results[0].removed);
    let mut restricted = push.config().clone();
    restricted.hosts.clear();
    let restricted = PushService::with_transport(push.pool.clone(), restricted, recorder.clone());
    assert!(
        restricted.send("owner", &payload).await.unwrap()[0]
            .status
            .is_none()
    );
    assert_eq!(recorder.0.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn queue_replays_retain_receipts_until_item_deletion_and_drop_stale_deliveries() {
    use crate::{
        inbox::{InboxMessage, InboxScope, Mutation},
        store::InboxStore,
    };
    let (push, recorder) = service().await;
    let inbox = InboxStore::new(push.pool.clone());
    inbox.migrate().await.unwrap();
    push.migrate().await.unwrap();
    let message = InboxMessage::new("Hello").push();
    let payload = PushPayload::new("row", "Hello", "https://acme.test/open");
    inbox
        .record("owner", "without-device", "example", &message)
        .await
        .unwrap();
    assert!(
        !push
            .enqueue("owner", "without-device", &payload, 0)
            .await
            .unwrap()
    );
    push.subscribe("owner", None, subscribe("one"), None)
        .await
        .unwrap();
    assert!(
        !push
            .enqueue("owner", "without-device", &payload, 0)
            .await
            .unwrap()
    );

    inbox
        .record("owner", "row", "example", &message)
        .await
        .unwrap();
    assert!(push.enqueue("owner", "row", &payload, 0).await.unwrap());
    assert!(!push.enqueue("owner", "row", &payload, 0).await.unwrap());
    assert_eq!(push.deliver_due(&inbox, 1).await.unwrap().len(), 1);
    assert!(!push.enqueue("owner", "row", &payload, 0).await.unwrap());
    inbox.retract("owner", "row").await.unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM inertiaui_push_jobs WHERE delivery_id='row'")
            .fetch_one(&push.pool)
            .await
            .unwrap();
    assert_eq!(left, 0);

    inbox
        .record("owner", "delayed", "example", &message)
        .await
        .unwrap();
    assert!(
        push.enqueue("owner", "delayed", &payload, 10)
            .await
            .unwrap()
    );
    assert!(push.deliver_due(&inbox, 10).await.unwrap().is_empty());

    let key = message.clone().key("event");
    inbox.record("owner", "old", "example", &key).await.unwrap();
    push.enqueue("owner", "old", &payload, 0).await.unwrap();
    inbox.record("owner", "new", "example", &key).await.unwrap();
    assert!(push.deliver_due(&inbox, 1).await.unwrap().is_empty());
    assert!(!push.enqueue("owner", "old", &payload, 0).await.unwrap());

    inbox
        .record("owner", "read", "example", &message)
        .await
        .unwrap();
    push.enqueue("owner", "read", &payload, 0).await.unwrap();
    inbox
        .mutate(&InboxScope::new("owner"), "read", Mutation::Read)
        .await
        .unwrap();
    assert!(push.deliver_due(&inbox, 4).await.unwrap().is_empty());
    assert_eq!(recorder.0.lock().unwrap().len(), 1);
}

#[test]
fn debug_output_redacts_the_private_key_endpoints_and_tokens() {
    let (public, private) = Vapid::generate_keys().unwrap();
    let config = PushConfig::new(&public, &private, "mailto:push@acme.test").unwrap();
    let endpoint = Url::parse("https://fcm.googleapis.com/fcm/send/device-token").unwrap();
    let authorization = config
        .vapid
        .authorization(&endpoint, 4_102_444_800)
        .unwrap();
    let request = PushRequest {
        endpoint,
        body: vec![0; 3],
        authorization: authorization.clone(),
        ttl: 60,
        topic: "invoices".into(),
    };
    let subscription = subscribe("fcm/send/device-token");

    let outputs = [
        format!("{config:?}"),
        format!("{request:?}"),
        format!("{subscription:?}"),
    ];
    for output in &outputs {
        assert!(output.contains("[redacted]"), "{output}");
        for secret in [
            &private,
            "device-token",
            &authorization,
            "BTBZMqHH6r4Tts7J_aSIgg",
        ] {
            assert!(!output.contains(secret), "{output}");
        }
    }
    assert!(outputs[0].contains(&public), "{}", outputs[0]);
    assert!(outputs[1].contains("3 bytes"), "{}", outputs[1]);
}

#[test]
fn the_worker_script_matches_the_one_laravel_php_serves() {
    assert!(
        WORKER_SCRIPT == include_str!("../../../resources/push/worker.js"),
        "copy resources/push/worker.js to rust/src/push/worker.js"
    );
}
