use std::fs;
use std::path::PathBuf;

use serde::{de::DeserializeOwned, Serialize};

use crate::error::{KeplrError, Result};
use crate::storage::config::{config_dir, config_dir_async};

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
    fs::write(&path, data).map_err(|err| KeplrError::Storage(err.to_string()))?;
    set_secret_permissions(&path)?;
    Ok(())
}

pub async fn secrets_dir_async() -> Result<PathBuf> {
    let path = config_dir_async().await?.join("secrets");
    tokio::fs::create_dir_all(&path)
        .await
        .map_err(|err| KeplrError::Storage(err.to_string()))?;
    Ok(path)
}

pub async fn secret_file_path_async(name: &str) -> Result<PathBuf> {
    Ok(secrets_dir_async().await?.join(name))
}

pub async fn load_secret_async<T: DeserializeOwned>(name: &str) -> Result<T> {
    let path = secret_file_path_async(name).await?;
    let data = tokio::fs::read_to_string(path)
        .await
        .map_err(|err| KeplrError::Storage(err.to_string()))?;
    serde_json::from_str(&data).map_err(|err| KeplrError::Storage(err.to_string()))
}

pub async fn save_secret_async<T: Serialize>(name: &str, value: &T) -> Result<()> {
    let path = secret_file_path_async(name).await?;
    let data =
        serde_json::to_string_pretty(value).map_err(|err| KeplrError::Storage(err.to_string()))?;
    tokio::fs::write(&path, data)
        .await
        .map_err(|err| KeplrError::Storage(err.to_string()))?;
    set_secret_permissions_async(&path).await?;
    Ok(())
}

pub async fn delete_secret_async(name: &str) -> Result<()> {
    let path = secret_file_path_async(name).await?;
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(KeplrError::Storage(err.to_string())),
    }
}

#[cfg(unix)]
fn set_secret_permissions(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let permissions = fs::Permissions::from_mode(0o600);
    fs::set_permissions(path, permissions).map_err(|err| KeplrError::Storage(err.to_string()))
}

#[cfg(not(unix))]
fn set_secret_permissions(_path: &std::path::Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
async fn set_secret_permissions_async(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let permissions = fs::Permissions::from_mode(0o600);
    tokio::fs::set_permissions(path, permissions)
        .await
        .map_err(|err| KeplrError::Storage(err.to_string()))
}

#[cfg(not(unix))]
async fn set_secret_permissions_async(_path: &std::path::Path) -> Result<()> {
    Ok(())
}
