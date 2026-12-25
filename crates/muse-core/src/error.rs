//! One error type for the whole core. Messages are written for the person using
//! the app: they say what happened and, where possible, what to do next.
use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    NotFound(String),
    #[error("Local-only mode is on, so Muse AI did not contact {0}. Turn it off in Settings > Privacy to use online features.")]
    LocalOnly(String),
    #[error("Could not reach {host}: {reason}")]
    Network { host: String, reason: String },
    #[error("{host} answered with HTTP {status}{detail}")]
    Http { host: String, status: u16, detail: String },
    #[error("{0}")]
    Runtime(String),
    #[error("Not enough disk space: {needed} needed, {free} free on this drive.")]
    DiskFull { needed: String, free: String },
    #[error("Checksum mismatch for {0}. The incomplete file was removed; download it again.")]
    Checksum(String),
    #[error("Cancelled")]
    Cancelled,
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Unexpected data: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Invalid(_) => "invalid",
            Error::NotFound(_) => "not_found",
            Error::LocalOnly(_) => "local_only",
            Error::Network { .. } => "network",
            Error::Http { .. } => "http",
            Error::Runtime(_) => "runtime",
            Error::DiskFull { .. } => "disk_full",
            Error::Checksum(_) => "checksum",
            Error::Cancelled => "cancelled",
            Error::Db(_) => "database",
            Error::Io(_) => "io",
            Error::Json(_) => "data",
        }
    }

    /// Worth retrying automatically: the network or the server hiccuped.
    pub fn is_transient(&self) -> bool {
        matches!(self, Error::Network { .. })
            || matches!(self, Error::Http { status, .. } if *status == 429 || *status >= 500)
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("Error", 2)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}
