use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{KeplrError, Result};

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
            providers: vec![
                "google_drive".to_string(),
                "dropbox".to_string(),
                "onedrive".to_string(),
            ],
            default_threshold: 2,
            default_total_shards: 3,
            max_file_size: 10_737_418_240,
            chunk_size: 1_073_741_824,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }

        let data = fs::read_to_string(path).map_err(|err| KeplrError::Config(err.to_string()))?;
        toml::from_str(&data).map_err(|err| KeplrError::Config(err.to_string()))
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
        toml::from_str(&data).map_err(|err| KeplrError::Config(err.to_string()))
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

    use super::Config;

    #[test]
    fn default_config_has_expected_values() {
        let config = Config::default();

        assert_eq!(config.version, "0.1.0");
        assert_eq!(
            config.providers,
            vec!["google_drive", "dropbox", "onedrive"]
        );
        assert_eq!(config.default_threshold, 2);
        assert_eq!(config.default_total_shards, 3);
        assert_eq!(config.max_file_size, 10_737_418_240);
        assert_eq!(config.chunk_size, 1_073_741_824);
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
}
