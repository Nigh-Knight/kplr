use std::fs;
use std::path::PathBuf;

use serde::{de::DeserializeOwned, Serialize};

use crate::error::{KeplrError, Result};
use crate::storage::config::config_dir;

pub fn secrets_dir() -> Result<PathBuf> {
    let path = config_dir()?.join("secrets");
    fs::create_dir_all(&path).map_err(|err| KeplrError::Storage(err.to_string()))?;
    Ok(path)
}

pub fn secret_file_path(name: &str) -> Result<PathBuf> {
    Ok(secrets_dir()?.join(name))
}

pub fn load_secret<T: DeserializeOwned>(name: &str) -> Result<T> {
    let path = secret_file_path(name)?;
    let data = fs::read_to_string(path).map_err(|err| KeplrError::Storage(err.to_string()))?;
    serde_json::from_str(&data).map_err(|err| KeplrError::Storage(err.to_string()))
}

pub fn save_secret<T: Serialize>(name: &str, value: &T) -> Result<()> {
    let path = secret_file_path(name)?;
    let data =
        serde_json::to_string_pretty(value).map_err(|err| KeplrError::Storage(err.to_string()))?;
    fs::write(path, data).map_err(|err| KeplrError::Storage(err.to_string()))
}
