use thiserror::Error;

#[derive(Debug, Error)]
pub enum KeplrError {
    #[error("Crypto error: {0}")]
    Crypto(String),

    #[error("Provider error ({provider}): {message}")]
    Provider { provider: String, message: String },

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Config error: {0}")]
    Config(String),

    #[error("File error: {0}")]
    File(#[from] std::io::Error),

    #[error("Insufficient fragments: have {have}, need {need}")]
    InsufficientFragments { have: usize, need: usize },

    #[error("File too large: {size} bytes (max: {max} bytes)")]
    FileTooLarge { size: u64, max: u64 },

    #[error("Authentication failed for {provider}")]
    AuthFailed { provider: String },

    #[error("File not found: {0}")]
    NotFound(String),

    #[error("Other: {0}")]
    Other(#[from] anyhow::Error),
}

impl KeplrError {
    pub fn is_rate_limited(&self) -> bool {
        match self {
            KeplrError::Provider { message, .. } => {
                let lower = message.to_lowercase();
                // Filen: JSON body {"status":false,"message":"Rate limited."}
                // Koofr/Blomp: HTTP 429 "Too Many Requests"
                // MEGA: MEGAcmd surfaces -4 API_ERATELIMIT as "ERATELIMIT" in stderr
                lower.contains("rate limit")
                    || lower.contains("too many requests")
                    || lower.contains("eratelimit")
                    || lower.contains("service unavailable")
                    || lower.contains("503")
            }
            _ => false,
        }
    }
}

pub type Result<T> = std::result::Result<T, KeplrError>;
