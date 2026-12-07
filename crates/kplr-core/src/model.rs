use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Confidentiality {
    Encrypted,
    Plain,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Redundancy {
    Single,
    Resilient,
}
/// User preference only; never authorizes deletion or changes confidentiality.
/// Old named catalog values remain readable with explicit numeric mapping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Importance(u8);
impl Importance {
    pub fn new(score: u8) -> Option<Self> {
        (score <= 100).then_some(Self(score))
    }
    pub fn score(&self) -> u8 {
        self.0
    }
}
impl Serialize for Importance {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.0)
    }
}
impl<'de> Deserialize<'de> for Importance {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value {
            Number(u8),
            Legacy(String),
        }
        let score = match Value::deserialize(deserializer)? {
            Value::Number(n) => n,
            Value::Legacy(name) => match name.as_str() {
                "ordinary" => 25,
                "important" => 65,
                "unique" => 100,
                _ => return Err(serde::de::Error::custom("invalid importance")),
            },
        };
        Self::new(score).ok_or_else(|| serde::de::Error::custom("importance must be 0 to 100"))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Policy {
    pub confidentiality: Confidentiality,
    pub redundancy: Redundancy,
    pub placement: Vec<String>,
    pub importance: Importance,
    pub replaceable: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            confidentiality: Confidentiality::Encrypted,
            redundancy: Redundancy::Resilient,
            placement: vec![],
            importance: Importance(65),
            replaceable: false,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Catalog {
    pub version: u32,
    pub revision: u64,
    pub files: Vec<FileRecord>,
    pub jobs: Vec<Job>,
    pub events: Vec<Event>,
    #[serde(default)]
    pub reports: Vec<DiagnosticReport>,
    pub recovery_copy_at_ms: Option<u64>,
    /// Same-provider checkpoint; never evidence of independent account recovery.
    #[serde(default)]
    pub checkpoint_at_ms: Option<u64>,
}
impl Default for Catalog {
    fn default() -> Self {
        Self {
            version: 1,
            revision: 0,
            files: vec![],
            jobs: vec![],
            events: vec![],
            reports: vec![],
            recovery_copy_at_ms: None,
            checkpoint_at_ms: None,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileRecord {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub created_at_ms: u64,
    pub policy: Policy,
    pub chunks: Vec<Chunk>,
    pub sha256: String,
    pub verified_at_ms: Option<u64>,
    pub health: String,
}
impl FileRecord {
    pub fn provider_ids(&self) -> Vec<String> {
        let mut ids: Vec<_> = self
            .chunks
            .iter()
            .flat_map(|c| c.shards.iter().map(|s| s.provider.clone()))
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Chunk {
    pub index: u32,
    pub plaintext_len: usize,
    pub encoded_len: usize,
    pub shards: Vec<Shard>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shard {
    pub index: usize,
    pub provider: String,
    pub key: String,
    pub sha256: String,
    pub len: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Verification {
    pub file_id: String,
    pub checked_at_ms: u64,
    pub recoverable: bool,
    pub available: usize,
    pub expected: usize,
    pub detail: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Pending,
    Copied,
    Verified,
    Published,
    Complete,
    Failed,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub file_id: String,
    pub source: String,
    pub destination: String,
    pub state: JobState,
    pub not_before_ms: u64,
    pub updated_at_ms: u64,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub retire_source: bool,
    pub moves: Vec<ShardMove>,
    pub resume_state: Option<JobState>,
    #[serde(default)]
    pub next_retry_ms: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShardMove {
    pub chunk: usize,
    pub shard: usize,
    pub old_key: String,
    pub new_key: String,
    pub sha256: String,
    pub len: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagnosticReport {
    pub id: String,
    pub at_ms: u64,
    pub revision: u64,
    pub files: usize,
    pub unavailable: usize,
    pub degraded: usize,
    pub failed_jobs: usize,
    pub unknown: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub at_ms: u64,
    pub level: String,
    pub code: String,
    pub subject: Option<String>,
}
