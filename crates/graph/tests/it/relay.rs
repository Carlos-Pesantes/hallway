//! Deterministic behaviour tests for the Graph relay subscription manager and E2E decryption.

use std::sync::{Arc, Mutex};

use chrono::Duration;
use hallway_auth::Config;
use hallway_engine::{Session, TimelineRow};
use hallway_graph::{GraphProvider, RelayFeed, RelayInput, RelayStatus};
use hallway_http::{Method, Response};
use hallway_model::Presence;
use hallway_provider::{Capability, Provider};
use hallway_relay_protocol::crypto::encrypt_for_test;
use hallway_relay_protocol::{EphemeralKey, GraphNotification, GraphNotificationEnvelope};
use serde_json::json;

use super::{AllowAll, TestClock, row, t0, tenant, tokens};

#[derive(Clone, Default)]
struct ScriptedFeed(Arc<Mutex<Vec<RelayInput>>>);

impl ScriptedFeed {
    fn push(&self, input: RelayInput) {
        self.0.lock().unwrap().push(input);
    }
}

impl RelayFeed for ScriptedFeed {
    fn poll(&mut self) -> Vec<RelayInput> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

#[test]
fn relay_e2e_encrypted_chat_and_presence_arrive_without_extra_graph_get() {
    let seed = [0x42; 32];
    let clock = TestClock(Arc::new(Mutex::new(t0())));
    let feed = ScriptedFeed::default();
    let expected_key = EphemeralKey::generate_from_seed(seed, t0()).expect("deterministic key");

    let transport = tenant()
        .on(Method::Post, "markChatReadForUser", 204, "")
        .on(Method::Post, "/v1.0/subscriptions", 201, &json!({"id": "sub-auto", "expirationDateTime": "2026-11-24T16:25:00Z"}).to_string())
        // `Scripted::once` prepends (LIFO): list second call first so 1st=presence, 2nd=chats.
        .once(
            Method::Post,
            "/v1.0/subscriptions",
            Ok(Response::new(201, json!({"id": "sub-chats", "expirationDateTime": "2026-11-24T16:25:00Z"}).to_string())),
        )
        .once(
            Method::Post,
            "/v1.0/subscriptions",
            Ok(Response::new(201, json!({"id": "sub-presence", "expirationDateTime": "2026-11-24T16:25:00Z"}).to_string())),
        )
        .on(Method::Patch, "/v1.0/subscriptions/", 200, &json!({"id": "sub-chats", "expirationDateTime": "2026-11-24T17:10:00Z"}).to_string())
        .on(Method::Delete, "/v1.0/subscriptions/", 204, "");

    let seen = transport.seen.clone();
    let mut provider = GraphProvider::new(
        Config::new("client-1"),
        Some(tokens(120)),
        Box::new(|_| {}),
        Box::new(transport),
        Box::new(AllowAll),
        Box::new(clock.clone()),
    )
    .with_relay(Box::new(feed.clone()), seed);

    let mut session = Session::new(clock.clone());
    session.settle(&mut provider);

    // Open the group chat so messages render in the timeline.
    session.execute("nav.select", &json!({"conversation": "c-group"})).unwrap();
    session.settle(&mut provider);

    // Relay becomes ready with a signed hook URL.
    feed.push(RelayInput::Ready { hook_url: "https://relay.example.test/hook/signed-tok".into() });
    session.settle(&mut provider);

    assert!(provider.info().capabilities.has(Capability::Realtime));
    assert!(matches!(provider.relay_status(), RelayStatus::Live { subscriptions, .. } if subscriptions >= 2));

    // Extract the clientState Graph received for the chats and presence subscriptions.
    let sub_reqs: Vec<serde_json::Value> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.method == Method::Post && r.url.ends_with("/v1.0/subscriptions"))
        .map(|r| serde_json::from_slice(&r.body.clone().unwrap_or_default()).unwrap())
        .collect();
    assert!(sub_reqs.len() >= 2, "created presence and chats subscriptions: {sub_reqs:?}");
    let presence_req = sub_reqs.iter().find(|v| v["resource"].as_str().unwrap_or("").contains("presences")).expect("presence sub");
    let chats_req = sub_reqs.iter().find(|v| v["resource"].as_str().unwrap_or("").contains("getAllMessages")).expect("chats sub");
    assert_eq!(chats_req["includeResourceData"], json!(true));
    assert_eq!(chats_req["encryptionCertificate"], json!(expected_key.certificate_base64()));
    assert_eq!(chats_req["notificationUrl"], json!("https://relay.example.test/hook/signed-tok"));
    assert_eq!(chats_req["lifecycleNotificationUrl"], json!("https://relay.example.test/hook/signed-tok"));

    let chats_state = chats_req["clientState"].as_str().unwrap().to_string();
    let presence_state = presence_req["clientState"].as_str().unwrap().to_string();
    let gets_before = seen.lock().unwrap().iter().filter(|r| r.method == Method::Get && r.url.contains("/messages")).count();

    // Deliver an E2E encrypted rich ChatMessage notification (zero follow-up Graph GET!).
    let pushed_msg = json!({
        "id": "g-live-1",
        "chatId": "c-group",
        "messageType": "message",
        "createdDateTime": "2026-11-24T15:31:00Z",
        "lastModifiedDateTime": "2026-11-24T15:31:00Z",
        "from": {"user": {"id": "u-bo", "displayName": "Bo Lindqvist"}},
        "body": {"contentType": "html", "content": "<p>Glaze batch 42 is ready!</p>"}
    });
    let enc_msg =
        encrypt_for_test(&expected_key.public_key(), expected_key.certificate_id(), [0x19; 32], [0x29; 32], pushed_msg.to_string().as_bytes())
            .expect("encrypt message");

    // Also include a forged notification with wrong clientState — must be ignored.
    let envelope = GraphNotificationEnvelope {
        value: vec![
            GraphNotification {
                subscription_id: "sub-chats".into(),
                client_state: Some("forged-state".into()),
                change_type: Some("created".into()),
                encrypted_content: Some(enc_msg.clone()),
                ..GraphNotification::default()
            },
            GraphNotification {
                subscription_id: "sub-chats".into(),
                client_state: Some(chats_state.clone()),
                change_type: Some("created".into()),
                encrypted_content: Some(enc_msg),
                ..GraphNotification::default()
            },
        ],
        validation_tokens: Vec::new(),
    };
    feed.push(RelayInput::Notification { payload: serde_json::to_string(&envelope).unwrap() });
    session.settle(&mut provider);

    let gets_after = seen.lock().unwrap().iter().filter(|r| r.method == Method::Get && r.url.contains("/messages")).count();
    assert_eq!(gets_after, gets_before, "rich encrypted notification needs zero follow-up Graph GETs");

    let tl = session.view().timeline.expect("timeline");
    let matching = tl.rows.iter().filter(|row| matches!(row, TimelineRow::Message(m) if m.body.contains("Glaze batch 42 is ready!"))).count();
    assert_eq!(matching, 1, "genuine encrypted message rendered once and forged one dropped");

    // Deliver an E2E encrypted rich Presence notification for Bo.
    let pushed_presence = json!({"id": "u-bo", "availability": "DoNotDisturb", "activity": "Presenting"});
    let enc_presence =
        encrypt_for_test(&expected_key.public_key(), expected_key.certificate_id(), [0x3a; 32], [0x4a; 32], pushed_presence.to_string().as_bytes())
            .expect("encrypt presence");
    let p_env = GraphNotificationEnvelope {
        value: vec![GraphNotification {
            subscription_id: "sub-presence".into(),
            client_state: Some(presence_state),
            change_type: Some("updated".into()),
            encrypted_content: Some(enc_presence),
            ..GraphNotification::default()
        }],
        validation_tokens: Vec::new(),
    };
    feed.push(RelayInput::Notification { payload: serde_json::to_string(&p_env).unwrap() });
    session.settle(&mut provider);

    assert_eq!(row(&session.view(), "c-dm").and_then(|x| x.presence), Some(Presence::DoNotDisturb));

    // Advance clock to trigger automatic renewal before 55m expiry.
    clock.advance(Duration::minutes(42));
    session.settle(&mut provider);
    let patch_count = seen.lock().unwrap().iter().filter(|r| r.method == Method::Patch && r.url.contains("/subscriptions/")).count();
    assert!(patch_count >= 1, "expiring subscriptions are automatically renewed via PATCH");

    // Clean shutdown deletes active subscriptions.
    provider.shutdown_subscriptions();
    session.settle(&mut provider);
    let delete_count = seen.lock().unwrap().iter().filter(|r| r.method == Method::Delete && r.url.contains("/subscriptions/")).count();
    assert!(delete_count >= 2, "shutdown deletes active Graph subscriptions");
}

#[test]
fn relay_chats_all_403_falls_back_to_per_chat_and_disconnect_restores_polling() {
    let seed = [0x7c; 32];
    let clock = TestClock(Arc::new(Mutex::new(t0())));
    let feed = ScriptedFeed::default();

    let transport = tenant()
        .on(Method::Post, "markChatReadForUser", 204, "")
        // First subscription (presence) succeeds, second (chats/getAllMessages) returns 403,
        // subsequent per-chat subscriptions succeed.
        .on(Method::Post, "/v1.0/subscriptions", 201, &json!({"id": "sub-per-chat", "expirationDateTime": "2026-11-24T16:25:00Z"}).to_string())
        // `Scripted::once` prepends (LIFO): 1st=presence (201), 2nd=chats/getAllMessages (403).
        .once(
            Method::Post,
            "/v1.0/subscriptions",
            Ok(Response::new(403, json!({"error": {"code": "Forbidden", "message": "getAllMessages restricted"}}).to_string())),
        )
        .once(
            Method::Post,
            "/v1.0/subscriptions",
            Ok(Response::new(201, json!({"id": "sub-presence", "expirationDateTime": "2026-11-24T16:25:00Z"}).to_string())),
        );

    let seen = transport.seen.clone();
    let mut provider = GraphProvider::new(
        Config::new("client-1"),
        Some(tokens(120)),
        Box::new(|_| {}),
        Box::new(transport),
        Box::new(AllowAll),
        Box::new(clock.clone()),
    )
    .with_relay(Box::new(feed.clone()), seed);

    let mut session = Session::new(clock.clone());
    session.settle(&mut provider);
    session.execute("nav.select", &json!({"conversation": "c-group"})).unwrap();
    session.settle(&mut provider);

    feed.push(RelayInput::Ready { hook_url: "https://relay.example.test/hook/signed-tok".into() });
    session.settle(&mut provider);

    // Fallback created a per-chat subscription for /chats/c-group/messages.
    let sub_resources: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.method == Method::Post && r.url.ends_with("/v1.0/subscriptions"))
        .map(|r| {
            serde_json::from_slice::<serde_json::Value>(&r.body.clone().unwrap_or_default()).unwrap()["resource"].as_str().unwrap_or("").to_string()
        })
        .collect();
    assert!(sub_resources.iter().any(|r| r.contains("/chats/c-group/messages")), "fell back to per-chat subscription: {sub_resources:?}");

    // While live, 10s passing does NOT trigger active 5s polling on the subscribed open chat.
    let checks_while_live_before = seen.lock().unwrap().iter().filter(|r| r.url.contains("/chats/c-group/messages")).count();
    clock.advance(Duration::seconds(10));
    session.settle(&mut provider);
    let checks_while_live_after = seen.lock().unwrap().iter().filter(|r| r.url.contains("/chats/c-group/messages")).count();
    assert_eq!(checks_while_live_after, checks_while_live_before, "live relay slows open-chat polling to safety-net cadence");

    // Reconnecting immediately triggers a catch-up poll.
    feed.push(RelayInput::Reconnecting { reason: "network reset".into() });
    session.settle(&mut provider);
    assert!(matches!(provider.relay_status(), RelayStatus::Reconnecting { .. }));
    let checks_after_disconnect = seen.lock().unwrap().iter().filter(|r| r.url.contains("/chats/c-group/messages")).count();
    assert!(checks_after_disconnect > checks_while_live_after, "disconnect immediately triggers catch-up check");
}
