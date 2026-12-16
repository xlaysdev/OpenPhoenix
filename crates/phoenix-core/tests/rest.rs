use phoenix_core::{attachments::Upload, rest::Rest, Error};
use serde_json::json;
use std::time::{Duration, Instant};
use wiremock::{matchers::*, Mock, MockServer, ResponseTemplate};

fn msg() -> serde_json::Value {
    json!({ "id": "5", "channel_id": "1", "timestamp": "2026-01-01T00:00:00Z",
            "author": { "id": "2", "username": "bot" }, "content": "hi" })
}

#[tokio::test]
async fn retries_after_429() {
    let s = MockServer::start().await;
    Mock::given(path("/channels/1/messages"))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({ "retry_after": 0.3 })))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&s)
        .await;
    Mock::given(path("/channels/1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([msg()])))
        .mount(&s)
        .await;
    let t = Instant::now();
    let r = Rest::bot(&s.uri(), "x").unwrap().messages("1", None).await.unwrap();
    assert_eq!(r.len(), 1);
    assert!(t.elapsed() >= Duration::from_millis(300));
}

#[tokio::test]
async fn gives_up_on_long_rate_limit() {
    let s = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({ "retry_after": 900 })))
        .expect(1)
        .mount(&s)
        .await;
    let e = Rest::bot(&s.uri(), "x").unwrap().messages("1", None).await.unwrap_err();
    assert!(matches!(e, Error::RateLimited(_)));
}

#[tokio::test]
async fn waits_when_bucket_is_empty() {
    let s = MockServer::start().await;
    Mock::given(any())
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("x-ratelimit-remaining", "0")
                .insert_header("x-ratelimit-reset-after", "0.4")
                .set_body_json(json!([])),
        )
        .mount(&s)
        .await;
    let r = Rest::bot(&s.uri(), "x").unwrap();
    r.messages("1", None).await.unwrap();
    let t = Instant::now();
    r.messages("1", None).await.unwrap();
    assert!(t.elapsed() >= Duration::from_millis(380));
}

#[tokio::test]
async fn status_mapping() {
    for (code, kind) in [(401, "unauthorized"), (403, "forbidden"), (500, "api")] {
        let s = MockServer::start().await;
        Mock::given(any()).respond_with(ResponseTemplate::new(code)).mount(&s).await;
        let e = Rest::bot(&s.uri(), "x").unwrap().me().await.unwrap_err();
        assert_eq!(e.kind(), kind);
    }
}

#[tokio::test]
async fn path_injection_is_rejected_locally() {
    let r = Rest::bot("http://127.0.0.1:1", "x").unwrap();
    assert!(matches!(r.channels("1/../../x").await, Err(Error::Invalid(_))));
}

#[tokio::test]
async fn send_disables_mass_mentions() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_partial_json(json!({
            "allowed_mentions": { "parse": ["users"] }, "enforce_nonce": true
        })))
        .and(header("authorization", "Bot x"))
        .respond_with(ResponseTemplate::new(200).set_body_json(msg()))
        .expect(1)
        .mount(&s)
        .await;
    Rest::bot(&s.uri(), "x").unwrap().send_message("1", "@everyone", None, &[], "n").await.unwrap();
}

#[tokio::test]
async fn send_with_image_is_multipart() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_string_contains("payload_json"))
        .and(body_string_contains("files[0]"))
        .respond_with(ResponseTemplate::new(200).set_body_json(msg()))
        .expect(1)
        .mount(&s)
        .await;
    let f = [Upload { filename: "a.gif".into(), mime: "image/gif", bytes: b"GIF89a".to_vec() }];
    Rest::bot(&s.uri(), "x").unwrap().send_message("1", "", None, &f, "n").await.unwrap();
}
