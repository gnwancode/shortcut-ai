//! Error type shared by the whole core crate.

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// User-facing message (also rendered verbatim by the UI).
    #[error("{0}")]
    Msg(String),

    #[error("Kesalahan I/O: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON tidak valid: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Kesalahan database: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("Kesalahan jaringan: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Kesalahan penyimpanan kredensial: {0}")]
    Cred(String),
}

impl Error {
    pub fn msg(message: impl Into<String>) -> Self {
        Self::Msg(message.into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
