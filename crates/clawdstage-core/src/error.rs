//! The one error type of the core.

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Discord is not running (no IPC pipe answered)")]
    DiscordNotFound,

    #[error("Discord closed the connection: {0}")]
    DiscordClosed(String),

    #[error("Discord did not answer in time")]
    DiscordTimeout,

    /// Discord read the command and refused it. The connection is still good.
    #[error("Discord refused the command ({code}): {message}")]
    DiscordRefused { code: i64, message: String },

    #[error("unexpected data from Discord: {0}")]
    DiscordProtocol(&'static str),

    #[error("\"{0}\" would hide nothing; give a full path or a folder name")]
    NothingToHide(String),

    #[error("\"{0}\" is not a Discord application ID; it has 17 to 20 digits")]
    BadApplicationId(String),

    /// Without what was given: it may be nobody's business.
    #[error(
        "a button needs a text of 2 to 32 characters and a complete https:// address of at most 512"
    )]
    BadButton,

    #[error("{0}")]
    InvalidInput(String),
}
