use phoenix_core::{Error, Result};

const SERVICE: &str = "dev.xlaysdev.openphoenix";
pub const BOT_TOKEN: &str = "bot-token";
pub const OAUTH_TOKENS: &str = "oauth-tokens";

fn entry(name: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, name).map_err(err)
}

fn err(e: keyring::Error) -> Error {
    Error::Invalid(format!("System credential store error: {e}"))
}

pub fn get(name: &str) -> Result<Option<String>> {
    match entry(name)?.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(err(e)),
    }
}

pub fn set(name: &str, value: &str) -> Result<()> {
    entry(name)?.set_password(value).map_err(err)
}

pub fn delete(name: &str) -> Result<()> {
    match entry(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(err(e)),
    }
}
