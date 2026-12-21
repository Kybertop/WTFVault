use thiserror::Error;

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Lua parse error: {0}")]
    LuaParse(String),

    #[error("WoW installation not found at {0}")]
    WowNotFound(String),

    #[error("Account not found: {0}")]
    AccountNotFound(String),

    #[error("WoW process is currently running ({0}); operation blocked for safety")]
    WowRunning(String),

    #[error("Empty or fresh account guard triggered: {0}")]
    EmptyAccountGuard(String),

    #[error("Integrity mismatch for {path}: expected {expected}, got {actual}")]
    IntegrityMismatch {
        path: String,
        expected: String,
        actual: String,
    },

    #[error("Conflict detected between local state and cloud snapshot: {0}")]
    Conflict(String),

    #[error("Encryption error: {0}")]
    Crypto(String),

    #[error("Cloud provider error: {0}")]
    Cloud(String),

    #[error("Authentication required or failed: {0}")]
    Auth(String),

    #[error("Rollback error: {0}")]
    Rollback(String),

    #[error("{0}")]
    Auction(String),
}

pub type Result<T> = std::result::Result<T, VaultError>;
