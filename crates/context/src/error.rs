use thiserror::Error;

#[derive(Debug, Error)]
pub enum ContextError {
    #[error("aplikasi ini dikecualikan: {0}")]
    Denied(String),

    #[error("tidak ada jendela aktif")]
    NoWindow,

    #[error("jendela ini tidak bisa dibaca")]
    Capture,

    #[error("tidak ada konten yang bisa dibaca di layar")]
    NoContent,

    #[error("konteks layar tidak tersedia: {0}")]
    Unavailable(String),
}

pub type Result<T> = std::result::Result<T, ContextError>;
