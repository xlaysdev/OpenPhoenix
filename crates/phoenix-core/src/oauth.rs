use crate::{Error, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_util::sync::CancellationToken;
use url::Url;

pub const AUTHORIZE_URL: &str = "https://discord.com/oauth2/authorize";
const SCOPES: &str = "identify guilds";

#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
}

impl Tokens {
    pub fn needs_refresh(&self) -> bool {
        now() + 60 >= self.expires_at
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn random_token() -> String {
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    B64.encode(b)
}

pub fn challenge(verifier: &str) -> String {
    B64.encode(Sha256::digest(verifier.as_bytes()))
}

pub struct Pending {
    listener: TcpListener,
    verifier: String,
    state: String,
    client_id: String,
    redirect_uri: String,
}

/// Binds the loopback listener before the browser is opened, so the redirect cannot race it.
pub async fn begin(client_id: &str, port: u16) -> Result<(Pending, String)> {
    if client_id.is_empty() {
        return Err(Error::OAuth("Set your Application ID in Settings first.".into()));
    }
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| Error::OAuth(format!("Cannot listen on 127.0.0.1:{port}: {e}")))?;
    let port = listener.local_addr().map_err(|e| Error::OAuth(e.to_string()))?.port();
    let p = Pending {
        listener,
        verifier: random_token(),
        state: random_token(),
        client_id: client_id.to_owned(),
        redirect_uri: format!("http://127.0.0.1:{port}/callback"),
    };
    let url = Url::parse_with_params(
        AUTHORIZE_URL,
        [
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", p.redirect_uri.as_str()),
            ("scope", SCOPES),
            ("state", p.state.as_str()),
            ("code_challenge", challenge(&p.verifier).as_str()),
            ("code_challenge_method", "S256"),
        ],
    )
    .expect("constant base URL");
    Ok((p, url.into()))
}

#[derive(Debug, PartialEq)]
enum Callback {
    Code(String),
    Denied(String),
    Ignore,
}

fn parse_callback(target: &str, expected_state: &str) -> Callback {
    let Ok(url) = Url::parse(&format!("http://127.0.0.1{target}")) else {
        return Callback::Ignore;
    };
    if url.path() != "/callback" {
        return Callback::Ignore;
    }
    let get = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
    if get("state").as_deref() != Some(expected_state) {
        return Callback::Ignore;
    }
    if let Some(e) = get("error") {
        return Callback::Denied(e);
    }
    get("code").map_or(Callback::Ignore, Callback::Code)
}

async fn read_target(s: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut chunk).await.ok()?;
        if n == 0 || buf.len() + n > 16 * 1024 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let head = String::from_utf8_lossy(&buf);
    let mut parts = head.split_whitespace();
    (parts.next()? == "GET").then(|| parts.next().map(str::to_owned))?
}

async fn respond(s: &mut TcpStream, status: &str, body: &str) {
    let r = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = s.write_all(r.as_bytes()).await;
    let _ = s.shutdown().await;
}

impl Pending {
    async fn wait_for_code(&self) -> Result<String> {
        loop {
            let (mut s, _) = self
                .listener
                .accept()
                .await
                .map_err(|e| Error::OAuth(e.to_string()))?;
            // Browsers open speculative connections that never send a request.
            let Ok(Some(target)) =
                tokio::time::timeout(Duration::from_secs(3), read_target(&mut s)).await
            else {
                continue;
            };
            match parse_callback(&target, &self.state) {
                Callback::Code(code) => {
                    respond(&mut s, "200 OK", "Authorization received. You can close this tab and return to OpenPhoenix.").await;
                    return Ok(code);
                }
                Callback::Denied(e) => {
                    respond(&mut s, "200 OK", "Authorization was not granted. You can close this tab.").await;
                    return Err(Error::OAuth(format!("Authorization was not granted ({e}).")));
                }
                Callback::Ignore => respond(&mut s, "404 Not Found", "Not found").await,
            }
        }
    }

    pub async fn finish(self, api_base: &str, cancel: CancellationToken) -> Result<Tokens> {
        let code = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::OAuth("Sign-in cancelled.".into())),
            r = tokio::time::timeout(Duration::from_secs(180), self.wait_for_code()) =>
                r.map_err(|_| Error::OAuth("Sign-in timed out after 3 minutes.".into()))??,
        };
        token_request(
            api_base,
            &[
                ("client_id", self.client_id.as_str()),
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("code_verifier", self.verifier.as_str()),
            ],
        )
        .await
    }
}

async fn token_request(api_base: &str, form: &[(&str, &str)]) -> Result<Tokens> {
    #[derive(Deserialize)]
    struct Raw {
        access_token: String,
        refresh_token: String,
        expires_in: u64,
    }
    let res = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?
        .post(format!("{api_base}/oauth2/token"))
        .form(form)
        .send()
        .await?;
    let status = res.status();
    if !status.is_success() {
        let v: serde_json::Value = res.json().await.unwrap_or_default();
        let detail = v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("unknown");
        let hint = if status.as_u16() == 401 {
            " Check that \"Public Client\" is enabled for your application in the Developer Portal."
        } else {
            ""
        };
        return Err(Error::OAuth(format!("Token request failed ({status}): {detail}.{hint}")));
    }
    let raw: Raw = res.json().await?;
    Ok(Tokens {
        access_token: raw.access_token,
        refresh_token: raw.refresh_token,
        expires_at: now().saturating_add(raw.expires_in),
    })
}

pub async fn refresh(api_base: &str, client_id: &str, tokens: &Tokens) -> Result<Tokens> {
    token_request(
        api_base,
        &[
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", tokens.refresh_token.as_str()),
        ],
    )
    .await
}

pub async fn revoke(api_base: &str, client_id: &str, tokens: &Tokens) -> Result<()> {
    let res = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?
        .post(format!("{api_base}/oauth2/token/revoke"))
        .form(&[
            ("client_id", client_id),
            ("token", tokens.refresh_token.as_str()),
            ("token_type_hint", "refresh_token"),
        ])
        .send()
        .await?;
    if res.status().is_success() {
        Ok(())
    } else {
        Err(Error::OAuth(format!("Discord returned {} when revoking the token.", res.status())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{matchers::*, Mock, MockServer, ResponseTemplate};

    #[test]
    fn rfc7636_vector() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn callback_parsing() {
        assert_eq!(parse_callback("/callback?code=abc&state=s1", "s1"), Callback::Code("abc".into()));
        assert_eq!(parse_callback("/callback?code=abc&state=evil", "s1"), Callback::Ignore);
        assert_eq!(parse_callback("/callback?code=abc", "s1"), Callback::Ignore);
        assert_eq!(parse_callback("/favicon.ico", "s1"), Callback::Ignore);
        assert_eq!(
            parse_callback("/callback?error=access_denied&state=s1", "s1"),
            Callback::Denied("access_denied".into())
        );
    }

    #[tokio::test]
    async fn full_flow() {
        let api = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/oauth2/token"))
            .and(body_string_contains("code_verifier="))
            .and(body_string_contains("code=the-code"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "a", "refresh_token": "r", "expires_in": 3600
            })))
            .expect(1)
            .mount(&api)
            .await;
        let (pending, url) = begin("123", 0).await.unwrap();
        assert!(url.contains("code_challenge_method=S256") && !url.contains(&pending.verifier));
        let cb = format!("{}?code=the-code&state={}", pending.redirect_uri, pending.state);
        let browser = tokio::spawn(async move { reqwest::get(cb).await.unwrap().status() });
        let t = pending.finish(&api.uri(), CancellationToken::new()).await.unwrap();
        assert_eq!(t.access_token, "a");
        assert!(!t.needs_refresh());
        assert!(browser.await.unwrap().is_success());
    }

    #[tokio::test]
    async fn cancellation() {
        let (pending, _) = begin("123", 0).await.unwrap();
        let c = CancellationToken::new();
        c.cancel();
        assert!(pending.finish("http://127.0.0.1:1", c).await.is_err());
    }
}
