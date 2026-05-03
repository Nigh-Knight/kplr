use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{KeplrError, Result};

const DEFAULT_MAX_FILE_SIZE: u64 = 10_737_418_240;
const DEFAULT_CHUNK_SIZE: u64 = 1_073_741_824;
const LEGACY_CHUNK_SIZE: u64 = 67_108_864;
const LEGACY_ONE_GIB: u64 = 1_073_741_824;
const LEGACY_THRESHOLD: u8 = 2;
const LEGACY_TOTAL_SHARDS: u8 = 3;
const PREVIOUS_TOTAL_SHARDS: u8 = 8;
pub const DEFAULT_ERASURE_THRESHOLD: u8 = 5;

pub const FIXED_PROVIDER_CATALOG: [&str; 7] = [
    "google_drive",
    "dropbox",
    "onedrive",
    "mega",
    "blomp",
    "koofr",
    "filen",
];
pub const ACTIVE_TOTAL_SHARDS: u8 = FIXED_PROVIDER_CATALOG.len() as u8;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Config {
    pub version: String,
    pub providers: Vec<String>,
    pub default_threshold: u8,
    pub default_total_shards: u8,
    pub max_file_size: u64,
    pub chunk_size: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: "0.1.0".to_string(),
            providers: FIXED_PROVIDER_CATALOG
                .iter()
                .map(|provider| (*provider).to_string())
                .collect(),
            default_threshold: DEFAULT_ERASURE_THRESHOLD,
            default_total_shards: ACTIVE_TOTAL_SHARDS,
            max_file_size: DEFAULT_MAX_FILE_SIZE,
            chunk_size: DEFAULT_CHUNK_SIZE,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }

        let data = fs::read_to_string(path).map_err(|err| KeplrError::Config(err.to_string()))?;
        let mut config: Self =
            toml::from_str(&data).map_err(|err| KeplrError::Config(err.to_string()))?;
        config.migrate_legacy_limits();
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| KeplrError::Config(err.to_string()))?;
        }

        let data =
            toml::to_string_pretty(self).map_err(|err| KeplrError::Config(err.to_string()))?;
        fs::write(path, data).map_err(|err| KeplrError::Config(err.to_string()))
    }

    pub async fn load_async(path: &Path) -> Result<Self> {
        if !tokio::fs::try_exists(path)
            .await
            .map_err(|err| KeplrError::Config(err.to_string()))?
        {
            return Ok(Self::default());
        }

        let data = tokio::fs::read_to_string(path)
            .await
            .map_err(|err| KeplrError::Config(err.to_string()))?;
        let mut config: Self =
            toml::from_str(&data).map_err(|err| KeplrError::Config(err.to_string()))?;
        config.migrate_legacy_limits();
        Ok(config)
    }

    pub async fn save_async(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|err| KeplrError::Config(err.to_string()))?;
        }

        let data =
            toml::to_string_pretty(self).map_err(|err| KeplrError::Config(err.to_string()))?;
        tokio::fs::write(path, data)
            .await
            .map_err(|err| KeplrError::Config(err.to_string()))
    }

    fn migrate_legacy_limits(&mut self) {
        if self.max_file_size == LEGACY_ONE_GIB {
            self.max_file_size = DEFAULT_MAX_FILE_SIZE;
        }

        if self.chunk_size == 0 || self.chunk_size == LEGACY_CHUNK_SIZE {
            self.chunk_size = DEFAULT_CHUNK_SIZE;
        }

        if self.default_threshold == LEGACY_THRESHOLD
            && self.default_total_shards == LEGACY_TOTAL_SHARDS
        {
            self.default_threshold = DEFAULT_ERASURE_THRESHOLD;
            self.default_total_shards = ACTIVE_TOTAL_SHARDS;
        }

        if self.default_total_shards == PREVIOUS_TOTAL_SHARDS {
            self.default_threshold = DEFAULT_ERASURE_THRESHOLD;
            self.default_total_shards = ACTIVE_TOTAL_SHARDS;
        }

        self.providers = self
            .providers
            .iter()
            .map(|provider| {
                if provider == "yandex_disk" {
                    "blomp".to_string()
                } else {
                    provider.clone()
                }
            })
            .collect();

        let active_set = FIXED_PROVIDER_CATALOG
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        self.providers
            .retain(|provider| active_set.contains(provider.as_str()));

        if self.providers.len() < FIXED_PROVIDER_CATALOG.len() {
            self.providers = FIXED_PROVIDER_CATALOG
                .iter()
                .map(|provider| (*provider).to_string())
                .collect();
        }
    }
}

pub fn config_dir() -> Result<PathBuf> {
    let base = dirs::config_dir()
        .ok_or_else(|| KeplrError::Config("unable to determine config directory".to_string()))?;
    let path = base.join("keplr");
    fs::create_dir_all(&path).map_err(|err| KeplrError::Config(err.to_string()))?;
    Ok(path)
}

pub fn config_file_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("config.toml"))
}

pub fn manifest_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("manifest.db"))
}

pub async fn config_dir_async() -> Result<PathBuf> {
    let base = dirs::config_dir()
        .ok_or_else(|| KeplrError::Config("unable to determine config directory".to_string()))?;
    let path = base.join("keplr");
    tokio::fs::create_dir_all(&path)
        .await
        .map_err(|err| KeplrError::Config(err.to_string()))?;
    Ok(path)
}

pub async fn config_file_path_async() -> Result<PathBuf> {
    Ok(config_dir_async().await?.join("config.toml"))
}

pub async fn manifest_path_async() -> Result<PathBuf> {
    Ok(config_dir_async().await?.join("manifest.db"))
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::{
        Config, ACTIVE_TOTAL_SHARDS, DEFAULT_CHUNK_SIZE, DEFAULT_ERASURE_THRESHOLD,
        DEFAULT_MAX_FILE_SIZE, FIXED_PROVIDER_CATALOG,
    };

    #[test]
    fn default_config_has_expected_values() {
        let config = Config::default();

        assert_eq!(config.version, "0.1.0");
        assert_eq!(
            config.providers,
            FIXED_PROVIDER_CATALOG
                .iter()
                .map(|provider| (*provider).to_string())
                .collect::<Vec<_>>()
        );
        assert_eq!(config.default_threshold, DEFAULT_ERASURE_THRESHOLD);
        assert_eq!(config.default_total_shards, ACTIVE_TOTAL_SHARDS);
        assert_eq!(config.max_file_size, DEFAULT_MAX_FILE_SIZE);
        assert_eq!(config.chunk_size, DEFAULT_CHUNK_SIZE);
    }

    #[test]
    fn save_then_load_gives_same_config() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let config = Config::default();

        config.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();

        assert_eq!(loaded, config);
    }

    #[test]
    fn load_missing_file_returns_default() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing.toml");

        let loaded = Config::load(&path).unwrap();

        assert_eq!(loaded, Config::default());
    }

    #[test]
    fn load_migrates_legacy_max_file_size() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
version = "0.1.0"
providers = ["google_drive", "dropbox", "onedrive"]
default_threshold = 2
default_total_shards = 3
max_file_size = 1073741824
chunk_size = 67108864
"#,
        )
        .unwrap();

        let loaded = Config::load(&path).unwrap();

        assert_eq!(loaded.max_file_size, DEFAULT_MAX_FILE_SIZE);
        assert_eq!(loaded.chunk_size, DEFAULT_CHUNK_SIZE);
        assert_eq!(loaded.default_threshold, DEFAULT_ERASURE_THRESHOLD);
        assert_eq!(loaded.default_total_shards, ACTIVE_TOTAL_SHARDS);
        assert_eq!(
            loaded.providers,
            FIXED_PROVIDER_CATALOG
                .iter()
                .map(|provider| (*provider).to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn load_replaces_yandex_and_removes_old_catalog_entries() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
version = "0.1.0"
providers = ["google_drive", "dropbox", "onedrive", "mega", "box", "mediafire", "yandex_disk", "koofr"]
default_threshold = 4
default_total_shards = 8
max_file_size = 10737418240
chunk_size = 1073741824
"#,
        )
        .unwrap();

        let loaded = Config::load(&path).unwrap();

        assert_eq!(loaded.default_total_shards, ACTIVE_TOTAL_SHARDS);
        assert!(loaded.providers.contains(&"blomp".to_string()));
        assert_eq!(
            loaded.providers,
            FIXED_PROVIDER_CATALOG
                .iter()
                .map(|provider| (*provider).to_string())
                .collect::<Vec<_>>()
        );
    }
}
