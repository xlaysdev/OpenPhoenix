use crate::{attachments::Upload, models::*, settings::is_snowflake, Error, Result};
use reqwest::{header, multipart, Method, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::{sleep_until, Instant};

pub const DEFAULT_API_BASE: &str = "https://discord.com/api/v10";
const USER_AGENT: &str = concat!(
    "DiscordBot (https://github.com/xlaysdev/OpenPhoenix, ",
    env!("CARGO_PKG_VERSION"),
    ")"
);
const MAX_429_RETRIES: u32 = 3;
const MAX_WAIT: f64 = 60.0;

type Gate = Arc<tokio::sync::Mutex<Option<Instant>>>;

#[derive(Clone)]
pub struct Rest {
    http: reqwest::Client,
    base: String,
    authorization: header::HeaderValue,
    buckets: Arc<Mutex<HashMap<String, Gate>>>,
    global: Arc<Mutex<Option<Instant>>>,
}

fn seconds(v: f64) -> Duration {
    Duration::from_secs_f64(if v.is_finite() { v.clamp(0.0, MAX_WAIT) } else { 1.0 })
}

fn id(s: &str) -> Result<&str> {
    if is_snowflake(s) {
        Ok(s)
    } else {
        Err(Error::Invalid(format!("Invalid Discord ID: {s:?}")))
    }
}

impl Rest {
    pub fn bot(base: &str, token: &str) -> Result<Self> {
        Self::new(base, &format!("Bot {token}"))
    }

    pub fn bearer(base: &str, token: &str) -> Result<Self> {
        Self::new(base, &format!("Bearer {token}"))
    }

    fn new(base: &str, auth: &str) -> Result<Self> {
        let mut authorization = header::HeaderValue::from_str(auth)
            .map_err(|_| Error::Invalid("The token contains invalid characters.".into()))?;
        authorization.set_sensitive(true);
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
            authorization,
            buckets: Default::default(),
            global: Default::default(),
        })
    }

    /// Requests sharing a route key are serialized, so a reported
    /// `remaining: 0` is honoured before the next one leaves.
    async fn request(
        &self,
        route: String,
        build: impl Fn(&reqwest::Client, &str) -> Result<reqwest::RequestBuilder>,
    ) -> Result<Value> {
        let gate = self.buckets.lock().unwrap().entry(route).or_default().clone();
        let mut blocked_until = gate.lock().await;
        let mut retries = 0;
        loop {
            if let Some(t) = *blocked_until {
                sleep_until(t).await;
            }
            let global = *self.global.lock().unwrap();
            if let Some(t) = global {
                sleep_until(t).await;
            }
            let res = build(&self.http, &self.base)?
                .header(header::AUTHORIZATION, self.authorization.clone())
                .send()
                .await?;
            let status = res.status();
            let num = |name: &str| {
                res.headers().get(name)?.to_str().ok()?.parse::<f64>().ok()
            };
            *blocked_until = match (num("x-ratelimit-remaining"), num("x-ratelimit-reset-after")) {
                (Some(r), Some(after)) if r < 1.0 => Some(Instant::now() + seconds(after)),
                _ => None,
            };
            let retry_header = num("retry-after");
            let body = res.bytes().await?;
            let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

            if status == StatusCode::TOO_MANY_REQUESTS {
                let wait = value["retry_after"].as_f64().or(retry_header).unwrap_or(1.0);
                if retries >= MAX_429_RETRIES || wait > MAX_WAIT {
                    *blocked_until = Some(Instant::now() + seconds(wait));
                    return Err(Error::RateLimited(wait));
                }
                retries += 1;
                let until = Instant::now() + seconds(wait);
                if value["global"].as_bool() == Some(true) {
                    *self.global.lock().unwrap() = Some(until);
                }
                *blocked_until = Some(until);
                continue;
            }
            if status.is_success() {
                return Ok(value);
            }
            let message = value["message"]
                .as_str()
                .unwrap_or(status.canonical_reason().unwrap_or("request failed"))
                .to_owned();
            return Err(match status {
                StatusCode::UNAUTHORIZED => Error::Unauthorized,
                StatusCode::FORBIDDEN => Error::Forbidden(message),
                _ => Error::Api { status: status.as_u16(), message },
            });
        }
    }

    async fn get<T: DeserializeOwned>(&self, route: String, path: String) -> Result<T> {
        let v = self
            .request(route, |c, base| Ok(c.request(Method::GET, format!("{base}{path}"))))
            .await?;
        serde_json::from_value(v)
            .map_err(|e| Error::Invalid(format!("Unexpected response from Discord: {e}")))
    }

    pub async fn me(&self) -> Result<User> {
        self.get("me".into(), "/users/@me".into()).await
    }

    pub async fn user(&self, user: &str) -> Result<User> {
        let user = id(user)?;
        self.get("user".into(), format!("/users/{user}")).await
    }

    pub async fn guilds(&self) -> Result<Vec<Guild>> {
        let mut all: Vec<Guild> = Vec::new();
        let mut after = "0".to_owned();
        for _ in 0..50 {
            let page: Vec<Guild> = self
                .get("guilds".into(), format!("/users/@me/guilds?limit=200&after={after}"))
                .await?;
            let full = page.len() == 200;
            if let Some(max) = page.iter().filter_map(|g| g.id.parse::<u64>().ok()).max() {
                after = max.to_string();
            }
            all.extend(page);
            if !full {
                break;
            }
        }
        Ok(all)
    }

    pub async fn channels(&self, guild: &str) -> Result<Vec<Channel>> {
        let g = id(guild)?;
        self.get(format!("channels:{g}"), format!("/guilds/{g}/channels")).await
    }

    pub async fn roles(&self, guild: &str) -> Result<Vec<Role>> {
        let g = id(guild)?;
        self.get(format!("roles:{g}"), format!("/guilds/{g}/roles")).await
    }

    pub async fn members(&self, guild: &str, after: Option<&str>) -> Result<Vec<Member>> {
        let g = id(guild)?;
        let after = id(after.unwrap_or("0"))?;
        self.get(format!("members:{g}"), format!("/guilds/{g}/members?limit=200&after={after}"))
            .await
    }

    pub async fn messages(&self, channel: &str, before: Option<&str>) -> Result<Vec<Message>> {
        let c = id(channel)?;
        let mut path = format!("/channels/{c}/messages?limit=50");
        if let Some(b) = before {
            path += &format!("&before={}", id(b)?);
        }
        self.get(format!("messages:{c}"), path).await
    }

    pub async fn send_message(
        &self,
        channel: &str,
        content: &str,
        reply_to: Option<&str>,
        files: &[Upload],
        nonce: &str,
    ) -> Result<Message> {
        let c = id(channel)?;
        if content.trim().is_empty() && files.is_empty() {
            return Err(Error::Invalid("The message is empty.".into()));
        }
        if content.chars().count() > 2000 {
            return Err(Error::Invalid("Messages are limited to 2000 characters.".into()));
        }
        let mut payload = json!({
            "content": content,
            "nonce": nonce,
            "enforce_nonce": true,
            // @everyone, @here and role pings are deliberately not enabled.
            "allowed_mentions": { "parse": ["users"], "replied_user": true },
        });
        if let Some(r) = reply_to {
            payload["message_reference"] = json!({ "message_id": id(r)? });
        }
        if !files.is_empty() {
            payload["attachments"] = files
                .iter()
                .enumerate()
                .map(|(i, f)| json!({ "id": i, "filename": f.filename }))
                .collect();
        }
        let v = self
            .request(format!("send:{c}"), |http, base| {
                let req = http.post(format!("{base}/channels/{c}/messages"));
                if files.is_empty() {
                    return Ok(req.json(&payload));
                }
                let mut form = multipart::Form::new().part(
                    "payload_json",
                    multipart::Part::text(payload.to_string()).mime_str("application/json")?,
                );
                for (i, f) in files.iter().enumerate() {
                    form = form.part(
                        format!("files[{i}]"),
                        multipart::Part::bytes(f.bytes.clone())
                            .file_name(f.filename.clone())
                            .mime_str(f.mime)?,
                    );
                }
                Ok(req.multipart(form))
            })
            .await?;
        serde_json::from_value(v)
            .map_err(|e| Error::Invalid(format!("Unexpected response from Discord: {e}")))
    }

    pub async fn gateway_url(&self) -> Result<String> {
        let v: Value = self.get("gateway".into(), "/gateway/bot".into()).await?;
        v["url"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| Error::Invalid("Discord did not return a Gateway URL.".into()))
    }
}
