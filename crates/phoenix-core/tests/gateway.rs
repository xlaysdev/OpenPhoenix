use futures_util::{SinkExt, StreamExt};
use phoenix_core::{
    gateway::{run, Event, State},
    rest::Rest,
};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::{net::TcpListener, sync::mpsc, time::timeout};
use tokio_tungstenite::{
    accept_async,
    tungstenite::{protocol::{frame::coding::CloseCode, CloseFrame}, Message},
    WebSocketStream,
};
use tokio_util::sync::CancellationToken;
use wiremock::{matchers::*, Mock, MockServer, ResponseTemplate};

type Sock = WebSocketStream<tokio::net::TcpStream>;

async fn accept(l: &TcpListener) -> Sock {
    let mut ws = accept_async(l.accept().await.unwrap().0).await.unwrap();
    send(&mut ws, json!({ "op": 10, "d": { "heartbeat_interval": 60000 } })).await;
    ws
}
async fn send(ws: &mut Sock, v: Value) {
    ws.send(Message::Text(v.to_string())).await.unwrap();
}
async fn recv_non_heartbeat(ws: &mut Sock) -> Value {
    loop {
        if let Message::Text(t) = ws.next().await.unwrap().unwrap() {
            let v: Value = serde_json::from_str(&t).unwrap();
            if v["op"] != 1 {
                return v;
            }
        }
    }
}
async fn wait_for(rx: &mut mpsc::UnboundedReceiver<Event>, f: impl Fn(&Event) -> bool) -> Event {
    timeout(Duration::from_secs(15), async {
        loop {
            let e = rx.recv().await.unwrap();
            if f(&e) {
                return e;
            }
        }
    })
    .await
    .expect("event not received")
}

async fn setup() -> (TcpListener, MockServer, mpsc::UnboundedReceiver<Event>, CancellationToken) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = MockServer::start().await;
    Mock::given(path("/gateway/bot"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "url": format!("ws://{}", l.local_addr().unwrap())
        })))
        .mount(&api)
        .await;
    let (tx, rx) = mpsc::unbounded_channel();
    let cancel = CancellationToken::new();
    let rest = Rest::bot(&api.uri(), "tok").unwrap();
    tokio::spawn(run(rest, "tok".into(), true, true, tx, cancel.clone()));
    (l, api, rx, cancel)
}

#[tokio::test]
async fn identifies_receives_and_resumes() {
    let (l, _api, mut rx, cancel) = setup().await;
    let mut ws = accept(&l).await;
    let id = recv_non_heartbeat(&mut ws).await;
    assert_eq!(id["op"], 2);
    assert_eq!(id["d"]["intents"], 1 | 1 << 9 | 1 << 15);
    send(&mut ws, json!({ "op": 0, "s": 1, "t": "READY", "d": {
        "session_id": "sess", "resume_gateway_url": format!("ws://{}", l.local_addr().unwrap())
    }}))
    .await;
    wait_for(&mut rx, |e| matches!(e, Event::Status { state: State::Connected, .. })).await;
    send(&mut ws, json!({ "op": 0, "s": 2, "t": "MESSAGE_CREATE", "d": {
        "id": "5", "channel_id": "1", "timestamp": "t", "author": { "id": "2", "username": "a" }
    }}))
    .await;
    wait_for(&mut rx, |e| matches!(e, Event::MessageCreate { .. })).await;
    send(&mut ws, json!({ "op": 7 })).await;
    wait_for(&mut rx, |e| matches!(e, Event::Status { state: State::Reconnecting, .. })).await;

    let mut ws2 = accept(&l).await;
    let resume = recv_non_heartbeat(&mut ws2).await;
    assert_eq!(resume["op"], 6);
    assert_eq!(resume["d"]["session_id"], "sess");
    assert_eq!(resume["d"]["seq"], 2);
    cancel.cancel();
}

#[tokio::test]
async fn disallowed_intent_is_fatal() {
    let (l, _api, mut rx, _cancel) = setup().await;
    let mut ws = accept(&l).await;
    recv_non_heartbeat(&mut ws).await;
    ws.close(Some(CloseFrame { code: CloseCode::from(4014), reason: "".into() })).await.unwrap();
    let e = wait_for(&mut rx, |e| matches!(e, Event::Status { state: State::Failed, .. })).await;
    let Event::Status { detail: Some(d), .. } = e else { panic!() };
    assert!(d.contains("Message Content"));
}
