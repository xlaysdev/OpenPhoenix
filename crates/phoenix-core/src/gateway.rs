use crate::{models::Message, rest::Rest, Error};
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::{sync::mpsc, time};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{protocol::{frame::coding::CloseCode, CloseFrame}, Message as Ws},
};
use tokio_util::sync::CancellationToken;

const GUILDS: u64 = 1 << 0;
const GUILD_MESSAGES: u64 = 1 << 9;
const MESSAGE_CONTENT: u64 = 1 << 15;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Status { state: State, detail: Option<String> },
    MessageCreate { message: Box<Message> },
    MessageUpdate { message: Box<Message> },
    MessageDelete { channel_id: String, ids: Vec<String> },
    GuildsChanged,
    ChannelsChanged { guild_id: String },
    /// A new session replaced the old one: events may have been missed.
    Resync,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Connecting,
    Connected,
    Reconnecting,
    Failed,
    Disconnected,
}

#[derive(Default)]
struct Session {
    id: Option<String>,
    resume_url: Option<String>,
    seq: Option<u64>,
    had_ready: bool,
}

impl Session {
    fn invalidate(&mut self) {
        self.id = None;
        self.resume_url = None;
        self.seq = None;
    }
}

enum End {
    Cancelled,
    Retry { reason: String, was_connected: bool },
    Fatal(String),
}

fn fatal_reason(code: u16) -> Option<&'static str> {
    Some(match code {
        4004 => "Discord rejected the bot token. Disconnect and enter a valid token.",
        4010 => "Discord rejected the shard configuration.",
        4011 => "This bot is in too many servers for a single connection (sharding required).",
        4012 => "Discord no longer accepts this Gateway API version. Update OpenPhoenix.",
        4013 => "Discord rejected the requested Gateway intents.",
        4014 => "The Message Content intent is not enabled for this bot. Enable it in the Developer Portal (Bot > Privileged Gateway Intents) or turn it off in OpenPhoenix settings.",
        _ => return None,
    })
}

fn backoff(attempt: u32) -> Duration {
    let base = 1u64 << attempt.min(6);
    Duration::from_millis(base.min(60) * 1000 + rand::thread_rng().gen_range(0..1000))
}

fn with_query(url: &str) -> String {
    format!("{}/?v=10&encoding=json", url.trim_end_matches('/'))
}

pub async fn run(
    rest: Rest,
    token: String,
    message_content: bool,
    allow_insecure: bool,
    events: mpsc::UnboundedSender<Event>,
    cancel: CancellationToken,
) {
    let status = |state, detail: Option<String>| {
        let _ = events.send(Event::Status { state, detail });
    };
    let mut session = Session::default();
    let mut attempt = 0u32;
    status(State::Connecting, None);
    loop {
        let url = match &session.resume_url {
            Some(u) => Ok(u.clone()),
            None => tokio::select! {
                _ = cancel.cancelled() => break,
                r = rest.gateway_url() => r,
            },
        };
        let end = match url {
            Ok(u) if u.starts_with("wss://") || (allow_insecure && u.starts_with("ws://")) => {
                connection(&u, &token, message_content, &mut session, &events, &cancel).await
            }
            Ok(_) => End::Fatal("Discord returned a Gateway URL that is not wss://.".into()),
            Err(Error::Unauthorized) => End::Fatal(fatal_reason(4004).unwrap().into()),
            Err(e) => End::Retry { reason: e.to_string(), was_connected: false },
        };
        match end {
            End::Cancelled => break,
            End::Fatal(reason) => return status(State::Failed, Some(reason)),
            End::Retry { reason, was_connected } => {
                if was_connected {
                    attempt = 0;
                } else if attempt >= 2 {
                    // The resume host may be gone; fall back to a fresh session.
                    session.invalidate();
                }
                status(State::Reconnecting, Some(reason));
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = time::sleep(backoff(attempt)) => {}
                }
                attempt = attempt.saturating_add(1);
            }
        }
    }
    status(State::Disconnected, None);
}

async fn connection(
    url: &str,
    token: &str,
    message_content: bool,
    session: &mut Session,
    events: &mpsc::UnboundedSender<Event>,
    cancel: &CancellationToken,
) -> End {
    let retry = |reason: String, was_connected| End::Retry { reason, was_connected };
    let connect = time::timeout(Duration::from_secs(20), connect_async(with_query(url)));
    let ws = tokio::select! {
        _ = cancel.cancelled() => return End::Cancelled,
        r = connect => match r {
            Ok(Ok((ws, _))) => ws,
            Ok(Err(e)) => return retry(format!("Gateway connection failed: {e}"), false),
            Err(_) => return retry("Gateway connection timed out.".into(), false),
        },
    };
    let (mut tx, mut rx) = ws.split();
    let mut connected = false;
    let mut acked = true;
    let mut interval: Option<Duration> = None;
    // Until HELLO arrives this doubles as the handshake deadline.
    let mut next_beat = time::Instant::now() + Duration::from_secs(20);

    loop {
        let frame = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = tx.close().await;
                return End::Cancelled;
            }
            _ = time::sleep_until(next_beat) => {
                let Some(every) = interval else {
                    return retry("Gateway did not send HELLO.".into(), false);
                };
                if !acked {
                    // A non-1000 close keeps the session resumable.
                    let _ = tx.send(Ws::Close(Some(CloseFrame {
                        code: CloseCode::from(4900), reason: "heartbeat timeout".into(),
                    }))).await;
                    return retry("Connection stopped responding.".into(), connected);
                }
                acked = false;
                let beat = json!({ "op": 1, "d": session.seq }).to_string();
                if tx.send(Ws::Text(beat)).await.is_err() {
                    return retry("Connection lost.".into(), connected);
                }
                next_beat = time::Instant::now() + every;
                continue;
            }
            f = rx.next() => f,
        };
        let text = match frame {
            Some(Ok(Ws::Text(t))) => t,
            Some(Ok(Ws::Close(c))) => {
                let code = c.map(|c| u16::from(c.code));
                if let Some(reason) = code.and_then(fatal_reason) {
                    return End::Fatal(reason.into());
                }
                if matches!(code, Some(4007 | 4009)) {
                    session.invalidate();
                }
                return retry(
                    code.map_or("Connection closed.".into(), |c| format!("Connection closed ({c}).")),
                    connected,
                );
            }
            Some(Ok(_)) => continue,
            Some(Err(e)) => return retry(format!("Connection lost: {e}"), connected),
            None => return retry("Connection lost.".into(), connected),
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        if let Some(s) = v["s"].as_u64() {
            session.seq = Some(s);
        }
        let reply = match v["op"].as_u64() {
            Some(10) => {
                let ms = v["d"]["heartbeat_interval"].as_u64().unwrap_or(41_250).clamp(50, 300_000);
                let every = Duration::from_millis(ms);
                interval = Some(every);
                next_beat = time::Instant::now() + every.mul_f64(rand::thread_rng().gen::<f64>());
                Some(match (&session.id, session.seq) {
                    (Some(id), Some(seq)) => json!({
                        "op": 6, "d": { "token": token, "session_id": id, "seq": seq }
                    }),
                    _ => {
                        let intents = GUILDS
                            | GUILD_MESSAGES
                            | if message_content { MESSAGE_CONTENT } else { 0 };
                        json!({ "op": 2, "d": {
                            "token": token, "intents": intents,
                            "properties": {
                                "os": std::env::consts::OS,
                                "browser": "OpenPhoenix", "device": "OpenPhoenix"
                            }
                        }})
                    }
                })
            }
            Some(11) => {
                acked = true;
                None
            }
            Some(1) => Some(json!({ "op": 1, "d": session.seq })),
            Some(7) => return retry("Discord requested a reconnect.".into(), connected),
            Some(9) => {
                if v["d"].as_bool() != Some(true) {
                    session.invalidate();
                }
                let wait = rand::thread_rng().gen_range(1000..5000);
                tokio::select! {
                    _ = cancel.cancelled() => return End::Cancelled,
                    _ = time::sleep(Duration::from_millis(wait)) => {}
                }
                return retry("Session was invalidated.".into(), connected);
            }
            Some(0) => {
                let t = v["t"].as_str().unwrap_or("");
                if matches!(t, "READY" | "RESUMED") {
                    connected = true;
                    if t == "READY" {
                        session.id = v["d"]["session_id"].as_str().map(str::to_owned);
                        session.resume_url = v["d"]["resume_gateway_url"].as_str().map(str::to_owned);
                        if session.had_ready {
                            let _ = events.send(Event::Resync);
                        }
                        session.had_ready = true;
                    }
                    let _ = events.send(Event::Status { state: State::Connected, detail: None });
                }
                if let Some(e) = dispatch(t, &v["d"]) {
                    let _ = events.send(e);
                }
                None
            }
            _ => None,
        };
        if let Some(r) = reply {
            if tx.send(Ws::Text(r.to_string())).await.is_err() {
                return retry("Connection lost.".into(), connected);
            }
        }
    }
}

fn dispatch(t: &str, d: &Value) -> Option<Event> {
    let s = |k: &str| d[k].as_str().map(str::to_owned);
    let message = || serde_json::from_value::<Message>(d.clone()).ok().map(Box::new);
    Some(match t {
        "MESSAGE_CREATE" => Event::MessageCreate { message: message()? },
        "MESSAGE_UPDATE" => Event::MessageUpdate { message: message()? },
        "MESSAGE_DELETE" => Event::MessageDelete { channel_id: s("channel_id")?, ids: vec![s("id")?] },
        "MESSAGE_DELETE_BULK" => Event::MessageDelete {
            channel_id: s("channel_id")?,
            ids: serde_json::from_value(d["ids"].clone()).ok()?,
        },
        "GUILD_CREATE" | "GUILD_UPDATE" | "GUILD_DELETE" => Event::GuildsChanged,
        "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "CHANNEL_DELETE" => {
            Event::ChannelsChanged { guild_id: s("guild_id")? }
        }
        _ => return None,
    })
}
