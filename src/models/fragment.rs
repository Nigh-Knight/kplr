use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fragment {
    pub id: String,
    pub file_id: String,
    pub fragment_index: u8,
    pub provider: String,
    pub provider_file_id: String,
    pub fragment_size: u64,
    pub fragment_hash: String,
}
