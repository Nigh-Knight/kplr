//! Portable storage rules. No filesystem, global configuration, or account credentials.
mod crypto;
mod engine;
mod model;
mod sharing;
mod store;

pub use crypto::{generate_key, hex_key, parse_key};
pub use engine::Engine;
pub use model::*;
pub use sharing::*;
pub use store::*;

pub const CHUNK_BYTES: usize = 1024 * 1024;
pub const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_CATALOG_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("object not found")]
    NotFound,
    #[error("catalog changed; reload before retrying")]
    Conflict,
    #[error("authorization failed; reconnect with valid credentials")]
    Unauthorized,
    #[error("provider capacity exhausted")]
    Quota,
    #[error("provider rate limited; retry later")]
    RateLimited,
    #[error("provider unavailable; check connection and retry")]
    Unavailable,
    #[error("integrity verification failed; no content released")]
    Integrity,
    #[error("{0}")]
    Invalid(String),
}
pub type Result<T> = std::result::Result<T, Error>;

pub fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
}

pub(crate) fn identifier() -> String {
    hex::encode(generate_key())
}
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
