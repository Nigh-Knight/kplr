use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub id: String,
    pub original_name: String,
    pub file_size: u64,
    pub file_hash: String,
    pub threshold: u8,
    pub total_shards: u8,
    pub kdf_salt: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub status: FileStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FileStatus {
    Uploading,
    Active,
    Deleted,
}

impl FileStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Uploading => "uploading",
            Self::Active => "active",
            Self::Deleted => "deleted",
        }
    }
}

impl FromStr for FileStatus {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value {
            "uploading" => Ok(Self::Uploading),
            "active" => Ok(Self::Active),
            "deleted" => Ok(Self::Deleted),
            _ => Err(format!("invalid file status: {value}")),
        }
    }
}

impl FileEntry {
    pub fn new(
        original_name: String,
        file_size: u64,
        file_hash: String,
        threshold: u8,
        total_shards: u8,
        kdf_salt: String,
        status: FileStatus,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            original_name,
            file_size,
            file_hash,
            threshold,
            total_shards,
            kdf_salt,
            created_at: chrono::Utc::now(),
            status,
        }
    }
}
