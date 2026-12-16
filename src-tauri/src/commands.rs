use crate::{
    secrets,
    state::{api_base, AppState},
};
use phoenix_core::{
    attachments, models::*, oauth, rest::Rest, settings::Settings, Error, Result,
};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio_util::sync::CancellationToken;

#[derive(Serialize)]
pub struct Bootstrap {
    settings: Settings,
    has_bot_token: bool,
    version: &'static str,
}

#[tauri::command]
pub fn bootstrap(state: State<'_, AppState>) -> Result<Bootstrap> {
    Ok(Bootstrap {
        settings: state.settings.lock().unwrap().clone(),
        has_bot_token: secrets::get(secrets::BOT_TOKEN)?.is_some(),
        version: env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<()> {
    settings.save(&state.settings_path)?;
    *state.settings.lock().unwrap() = settings;
    Ok(())
}

#[tauri::command]
pub async fn connect_bot(app: AppHandle, state: State<'_, AppState>, token: String) -> Result<User> {
    let token = token.trim().to_owned();
    if token.is_empty() {
        return Err(Error::Invalid("Enter a bot token.".into()));
    }
    // The "Bot" scheme is always used, so a user-account token cannot authenticate here.
    let rest = Rest::bot(&api_base(), &token)?;
    let me = rest.me().await?;
    if !me.bot {
        return Err(Error::Invalid("This is not a bot account.".into()));
    }
    secrets::set(secrets::BOT_TOKEN, &token)?;
    state.start_gateway(app, rest, token);
    Ok(me)
}

#[tauri::command]
pub async fn resume_bot(app: AppHandle, state: State<'_, AppState>) -> Result<User> {
    let token = secrets::get(secrets::BOT_TOKEN)?
        .ok_or_else(|| Error::Invalid("No saved bot token.".into()))?;
    let rest = Rest::bot(&api_base(), &token)?;
    let me = rest.me().await?;
    state.start_gateway(app, rest, token);
    Ok(me)
}

#[tauri::command]
pub fn disconnect_bot(state: State<'_, AppState>) -> Result<()> {
    if let Some(b) = state.bot.lock().unwrap().take() {
        b.cancel.cancel();
    }
    secrets::delete(secrets::BOT_TOKEN)
}

#[tauri::command]
pub async fn reconnect_gateway(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    let current = state.bot.lock().unwrap().as_ref().map(|b| (b.rest.clone(), b.token.clone()));
    let (rest, token) = current.ok_or_else(|| Error::Invalid("No bot is connected.".into()))?;
    state.start_gateway(app, rest, token);
    Ok(())
}

#[tauri::command]
pub fn gateway_status(state: State<'_, AppState>) -> Option<phoenix_core::gateway::Event> {
    state.gateway_status.lock().unwrap().clone()
}

#[tauri::command]
pub async fn guilds(state: State<'_, AppState>) -> Result<Vec<Guild>> {
    state.rest()?.guilds().await
}

#[tauri::command]
pub async fn channels(state: State<'_, AppState>, guild_id: String) -> Result<Vec<Channel>> {
    state.rest()?.channels(&guild_id).await
}

#[tauri::command]
pub async fn messages(
    state: State<'_, AppState>,
    channel_id: String,
    before: Option<String>,
) -> Result<Vec<Message>> {
    state.rest()?.messages(&channel_id, before.as_deref()).await
}

#[tauri::command]
pub async fn members(
    state: State<'_, AppState>,
    guild_id: String,
    after: Option<String>,
) -> Result<Vec<Member>> {
    state.rest()?.members(&guild_id, after.as_deref()).await
}

#[tauri::command]
pub async fn roles(state: State<'_, AppState>, guild_id: String) -> Result<Vec<Role>> {
    state.rest()?.roles(&guild_id).await
}

#[tauri::command]
pub async fn user_profile(state: State<'_, AppState>, user_id: String) -> Result<User> {
    state.rest()?.user(&user_id).await
}

#[derive(Serialize)]
pub struct Picked {
    handle: u64,
    name: String,
}

#[tauri::command]
pub async fn pick_images(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<Picked>> {
    // Never block a runtime worker on the dialog: it would stall Gateway event delivery.
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
        .pick_files(move |files| {
            let _ = tx.send(files);
        });
    let files = rx.await.ok().flatten().unwrap_or_default();
    let mut picked = state.picked.lock().unwrap();
    let mut out = Vec::new();
    for f in files {
        let path = f.into_path().map_err(|e| Error::Invalid(e.to_string()))?;
        picked.0 += 1;
        let handle = picked.0;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        picked.1.insert(handle, path);
        out.push(Picked { handle, name });
    }
    Ok(out)
}

#[tauri::command]
pub fn discard_images(state: State<'_, AppState>, handles: Vec<u64>) {
    let mut picked = state.picked.lock().unwrap();
    for h in handles {
        picked.1.remove(&h);
    }
}

#[tauri::command]
pub async fn send_message(
    state: State<'_, AppState>,
    channel_id: String,
    content: String,
    reply_to: Option<String>,
    handles: Vec<u64>,
    nonce: String,
) -> Result<Message> {
    let paths = {
        let picked = state.picked.lock().unwrap();
        handles
            .iter()
            .map(|h| {
                picked.1.get(h).cloned().ok_or_else(|| {
                    Error::Invalid("An attachment is no longer available. Add it again.".into())
                })
            })
            .collect::<Result<Vec<_>>>()?
    };
    let files = tauri::async_runtime::spawn_blocking(move || attachments::read_images(&paths))
        .await
        .map_err(|e| Error::Invalid(e.to_string()))??;
    let sent = state
        .rest()?
        .send_message(&channel_id, &content, reply_to.as_deref(), &files, &nonce)
        .await?;
    discard_images(state, handles);
    Ok(sent)
}

fn open(app: &AppHandle, url: &str) -> Result<()> {
    let parsed = url::Url::parse(url).map_err(|_| Error::Invalid("Invalid link.".into()))?;
    if parsed.scheme() != "https" {
        return Err(Error::Invalid("Only https:// links can be opened.".into()));
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| Error::Invalid(format!("Could not open the browser: {e}")))
}

#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> Result<()> {
    open(&app, &url)
}

#[derive(Serialize)]
pub struct Account {
    user: User,
    guilds: Vec<Guild>,
}

fn store(tokens: &oauth::Tokens) -> Result<()> {
    secrets::set(secrets::OAUTH_TOKENS, &serde_json::to_string(tokens).expect("serializable"))
}

fn stored() -> Result<Option<oauth::Tokens>> {
    Ok(secrets::get(secrets::OAUTH_TOKENS)?.and_then(|s| serde_json::from_str(&s).ok()))
}

async fn fetch_account(access_token: &str) -> Result<Account> {
    let rest = Rest::bearer(&api_base(), access_token)?;
    Ok(Account { user: rest.me().await?, guilds: rest.guilds().await? })
}

#[tauri::command]
pub async fn oauth_login(app: AppHandle, state: State<'_, AppState>) -> Result<Account> {
    let (client_id, port) = {
        let s = state.settings.lock().unwrap();
        (s.client_id.clone(), s.redirect_port)
    };
    let cancel = CancellationToken::new();
    if let Some(previous) = state.login.lock().unwrap().replace(cancel.clone()) {
        previous.cancel();
    }
    // Waits for a cancelled attempt to release the loopback port.
    let _guard = state.oauth_lock.lock().await;
    let (pending, url) = oauth::begin(&client_id, port).await?;
    open(&app, &url)?;
    let tokens = pending.finish(&api_base(), cancel).await?;
    store(&tokens)?;
    fetch_account(&tokens.access_token).await
}

#[tauri::command]
pub fn oauth_cancel(state: State<'_, AppState>) {
    if let Some(c) = state.login.lock().unwrap().take() {
        c.cancel();
    }
}

#[tauri::command]
pub async fn oauth_account(state: State<'_, AppState>) -> Result<Option<Account>> {
    let _guard = state.oauth_lock.lock().await;
    let Some(mut tokens) = stored()? else { return Ok(None) };
    if tokens.needs_refresh() {
        let client_id = state.settings.lock().unwrap().client_id.clone();
        tokens = oauth::refresh(&api_base(), &client_id, &tokens).await?;
        store(&tokens)?;
    }
    fetch_account(&tokens.access_token).await.map(Some)
}

#[tauri::command]
pub async fn oauth_logout(state: State<'_, AppState>) -> Result<Option<String>> {
    oauth_cancel(state.clone());
    let _guard = state.oauth_lock.lock().await;
    let tokens = stored()?;
    secrets::delete(secrets::OAUTH_TOKENS)?;
    let client_id = state.settings.lock().unwrap().client_id.clone();
    if let Some(t) = tokens {
        if let Err(e) = oauth::revoke(&api_base(), &client_id, &t).await {
            return Ok(Some(format!(
                "Signed out on this computer, but Discord did not confirm the revocation ({e}). You can revoke access in Discord under User Settings > Authorized Apps."
            )));
        }
    }
    Ok(None)
}
