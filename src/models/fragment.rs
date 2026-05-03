use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fragment {
    pub id: String,
    pub file_id: String,
    pub chunk_index: u32,
    pub fragment_index: u8,
    pub provider: String,
    pub provider_file_id: String,
    pub fragment_size: u64,
    pub fragment_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkMetadata {
    pub file_id: String,
    pub chunk_index: u32,
    pub encoding_scheme: EncodingScheme,
    pub threshold: u8,
    pub total_shards: u8,
    pub shard_size: u64,
    pub encrypted_len: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EncodingScheme {
    ReedSolomon,
    Shamir,
}

impl EncodingScheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReedSolomon => "reed_solomon",
            Self::Shamir => "shamir",
        }
    }
}

impl std::str::FromStr for EncodingScheme {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value {
            "reed_solomon" => Ok(Self::ReedSolomon),
            "shamir" => Ok(Self::Shamir),
            _ => Err(format!("invalid encoding scheme: {value}")),
        }
    }
}
