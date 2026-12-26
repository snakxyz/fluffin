// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    NotFound(String),
    #[error("Local-only mode is on, so Fluffin did not contact {0}. Turn it off in Settings > Privacy to use online features.")]
    LocalOnly(String),
    #[error("Could not reach {host}: {reason}")]
    Network { host: String, reason: String },
    #[error("{}", http_text(host, *status, detail))]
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

fn http_text(host: &str, status: u16, detail: &str) -> String {
    match status {
        429 => format!("{host} is limiting requests from your network for now. Wait a few minutes, then try again."),
        500..=599 if detail.is_empty() => format!("{host} has a problem right now (HTTP {status}). Try again later."),
        _ => format!("{host} answered with HTTP {status}{detail}"),
    }
}

#[cfg(test)]
#[test]
fn a_limit_is_explained() {
    let e = Error::Http { host: "huggingface.co".into(), status: 429, detail: ": We had to rate limit your IP".into() };
    assert_eq!(e.to_string(), "huggingface.co is limiting requests from your network for now. Wait a few minutes, then try again.");
}
