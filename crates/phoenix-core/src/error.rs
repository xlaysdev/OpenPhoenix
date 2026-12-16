use serde::{ser::SerializeStruct, Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Network error: {0}")]
    Network(String),
    #[error("Discord rejected the credentials (401). Sign in again.")]
    Unauthorized,
    #[error("Discord denied access (403): {0}")]
    Forbidden(String),
    #[error("Discord API error {status}: {message}")]
    Api { status: u16, message: String },
    #[error("Still rate limited by Discord after several attempts. Try again in {0:.0}s.")]
    RateLimited(f64),
    #[error("OAuth2: {0}")]
    OAuth(String),
    #[error("{0}")]
    Invalid(String),
}

impl Error {
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Network(_) => "network",
            Error::Unauthorized => "unauthorized",
            Error::Forbidden(_) => "forbidden",
            Error::Api { .. } => "api",
            Error::RateLimited(_) => "rate_limited",
            Error::OAuth(_) => "oauth",
            Error::Invalid(_) => "invalid",
        }
    }
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        // URLs can carry query data; keep them out of user-facing text.
        Error::Network(e.without_url().to_string())
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct("Error", 2)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

pub type Result<T> = std::result::Result<T, Error>;
