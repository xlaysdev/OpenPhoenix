use phoenix_core::{gateway, rest::Rest, settings::Settings, Error, Result};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub struct Bot {
    pub rest: Rest,
    pub token: String,
    pub cancel: CancellationToken,
}

pub struct AppState {
    pub settings_path: PathBuf,
    pub settings: Mutex<Settings>,
    pub bot: Mutex<Option<Bot>>,
    pub login: Mutex<Option<CancellationToken>>,
    /// Files chosen in the native dialog. The webview only ever sees the numeric handles.
    pub picked: Mutex<(u64, HashMap<u64, PathBuf>)>,
    pub oauth_lock: tokio::sync::Mutex<()>,
    /// Last status event, for a webview that subscribes after it was emitted.
    pub gateway_status: Arc<Mutex<Option<gateway::Event>>>,
}

impl AppState {
    pub fn new(settings_path: PathBuf) -> Self {
        Self {
            settings: Mutex::new(Settings::load(&settings_path)),
            settings_path,
            bot: Mutex::default(),
            login: Mutex::default(),
            picked: Mutex::default(),
            oauth_lock: tokio::sync::Mutex::new(()),
            gateway_status: Arc::default(),
        }
    }

    pub fn rest(&self) -> Result<Rest> {
        self.bot
            .lock()
            .unwrap()
            .as_ref()
            .map(|b| b.rest.clone())
            .ok_or_else(|| Error::Invalid("No bot is connected.".into()))
    }

    pub fn start_gateway(&self, app: AppHandle, rest: Rest, token: String) {
        let cancel = CancellationToken::new();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let message_content = self.settings.lock().unwrap().message_content_intent;
        let previous = self.bot.lock().unwrap().replace(Bot {
            rest: rest.clone(),
            token: token.clone(),
            cancel: cancel.clone(),
        });
        if let Some(p) = previous {
            p.cancel.cancel();
        }
        let guard = cancel.clone();
        let status = self.gateway_status.clone();
        *status.lock().unwrap() = None;
        tauri::async_runtime::spawn(async move {
            while let Some(event) = rx.recv().await {
                // Events from a superseded connection must not reach the UI.
                if guard.is_cancelled() {
                    break;
                }
                if matches!(event, gateway::Event::Status { .. }) {
                    *status.lock().unwrap() = Some(event.clone());
                }
                let _ = app.emit("gateway", event);
            }
        });
        tauri::async_runtime::spawn(gateway::run(
            rest,
            token,
            message_content,
            cfg!(debug_assertions),
            tx,
            cancel,
        ));
    }
}

pub fn api_base() -> String {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("OPENPHOENIX_API_BASE") {
        return v;
    }
    phoenix_core::rest::DEFAULT_API_BASE.to_owned()
}
