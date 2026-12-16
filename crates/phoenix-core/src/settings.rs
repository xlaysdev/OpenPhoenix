use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Discord application (client) ID. Public value; empty means unset.
    pub client_id: String,
    /// Loopback port for the OAuth2 redirect. Must match the registered redirect URI.
    pub redirect_port: u16,
    pub message_content_intent: bool,
    pub desktop_notifications: bool,
    pub notify_all_messages: bool,
    pub load_images: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            redirect_port: 53134,
            message_content_intent: true,
            desktop_notifications: true,
            notify_all_messages: false,
            load_images: true,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        if !self.client_id.is_empty() && !is_snowflake(&self.client_id) {
            return Err(Error::Invalid("Application ID must contain digits only.".into()));
        }
        if self.redirect_port < 1024 {
            return Err(Error::Invalid("Redirect port must be between 1024 and 65535.".into()));
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .filter(|s| s.validate().is_ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        let io = |e: std::io::Error| Error::Invalid(format!("Could not save settings: {e}"));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(io)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self).expect("serializable")).map_err(io)?;
        fs::rename(&tmp, path).map_err(io)
    }
}

pub fn is_snowflake(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u64>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snowflakes() {
        assert!(is_snowflake("123456789012345678"));
        for bad in ["", "12a", "../1", "1/2", "99999999999999999999"] {
            assert!(!is_snowflake(bad), "{bad}");
        }
    }

    #[test]
    fn roundtrip_and_corrupt_fallback() {
        let p = std::env::temp_dir().join(format!("phoenix-settings-{}.json", std::process::id()));
        let s = Settings { client_id: "42".into(), ..Default::default() };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
        fs::write(&p, b"{garbage").unwrap();
        assert_eq!(Settings::load(&p), Settings::default());
        let _ = fs::remove_file(p);
    }
}
