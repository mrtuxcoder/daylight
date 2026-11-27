use thiserror::Error;

#[derive(Error, Debug)]
pub enum DaylightError {
    #[error("DBus error: {0}")]
    Dbus(#[from] zbus::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Provider error: {0}")]
    Provider(String),

    #[error("KWin scripting error: {0}")]
    KWinScript(String),
}

pub type Result<T> = std::result::Result<T, DaylightError>;
