use async_trait::async_trait;
use dialoguer::{theme::ColorfulTheme, Password};
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "yandex_disk";
const SECRET_FILE: &str = "yandex_disk.json";
const ENV_TOKEN: &str = "KEPLR_YANDEX_DISK_API_TOKEN";
const API_BASE: &str = "https://cloud-api.yandex.net/v1/disk";
const APP_DIR: &str = "app:/keplr";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct YandexDiskSecrets {
    api_token: String,
}

pub struct YandexDiskProvider {
    api_token: String,
    http_client: Client,
}

impl YandexDiskProvider {
    pub async fn new() -> Result<Self> {
        let secrets: YandexDiskSecrets = load_secret_async(SECRET_FILE).await?;
        if secrets.api_token.trim().is_empty() {
            return Err(KeplrError::AuthFailed {
                provider: PROVIDER_NAME.to_string(),
            });
        }

        Ok(Self {
            api_token: secrets.api_token,
            http_client: Client::new(),
        })
    }

    pub async fn authenticate() -> Result<Self> {
        if let Ok(provider) = Self::new().await {
            provider.verify_access().await?;
            return Ok(provider);
        }

        let api_token = Self::prompt_or_load_token()?;
        let provider = Self {
            api_token: api_token.clone(),
            http_client: Client::new(),
        };
        provider.verify_access().await?;

        let secrets = YandexDiskSecrets { api_token };
        save_secret_async(SECRET_FILE, &secrets).await?;
        Ok(provider)
    }

    fn prompt_or_load_token() -> Result<String> {
        if let Ok(api_token) = std::env::var(ENV_TOKEN) {
            return Self::validate_token(api_token);
        }

        let api_token = Password::with_theme(&ColorfulTheme::default())
            .with_prompt("Yandex.Disk OAuth token")
            .interact()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;

        Self::validate_token(api_token)
    }

    fn validate_token(api_token: String) -> Result<String> {
        let api_token = api_token.trim().to_string();
        if api_token.is_empty() {
            return Err(KeplrError::AuthFailed {
                provider: PROVIDER_NAME.to_string(),
            });
        }

        Ok(api_token)
    }

    async fn verify_access(&self) -> Result<()> {
        self.quota().await.map(|_| ())
    }

    async fn create_dir_if_missing(&self) -> Result<()> {
        let response = self
            .http_client
            .put(format!("{API_BASE}/resources"))
            .header(AUTHORIZATION, format!("OAuth {}", self.api_token))
            .query(&[("path", APP_DIR)])
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if response.status().is_success() || response.status() == StatusCode::CONFLICT {
            return Ok(());
        }

        Err(Self::response_error("create directory", response).await)
    }

    async fn get_json(&self, endpoint: &str, query: &[(&str, &str)]) -> Result<Value> {
        let response = self
            .http_client
            .get(format!("{API_BASE}/{endpoint}"))
            .header(AUTHORIZATION, format!("OAuth {}", self.api_token))
            .query(query)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if !response.status().is_success() {
            return Err(Self::response_error("request", response).await);
        }

        response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn response_error(operation: &str, response: Response) -> KeplrError {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let body = body.trim();
        if body.is_empty() {
            Self::provider_error(format!("{operation} failed with status {status}"))
        } else {
            Self::provider_error(format!("{operation} failed with status {status}: {body}"))
        }
    }

    fn provider_error(message: String) -> KeplrError {
        KeplrError::Provider {
            provider: PROVIDER_NAME.to_string(),
            message,
        }
    }
}

#[async_trait]
impl CloudProvider for YandexDiskProvider {
    fn name(&self) -> &str {
        PROVIDER_NAME
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        self.create_dir_if_missing().await?;

        let remote_path = format!("{APP_DIR}/{file_name}");
        let json = self
            .get_json(
                "resources/upload",
                &[("path", remote_path.as_str()), ("overwrite", "false")],
            )
            .await?;
        let href = json
            .get("href")
            .and_then(Value::as_str)
            .ok_or_else(|| Self::provider_error("missing upload URL".to_string()))?;

        let response = self
            .http_client
            .put(href)
            .body(data.to_vec())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if !(response.status().is_success() || response.status() == StatusCode::CREATED) {
            return Err(Self::response_error("upload", response).await);
        }

        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        Ok(remote_path)
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let json = self
            .get_json("resources/download", &[("path", file_id)])
            .await?;
        let href = json
            .get("href")
            .and_then(Value::as_str)
            .ok_or_else(|| Self::provider_error("missing download URL".to_string()))?;

        let response = self
            .http_client
            .get(href)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if !response.status().is_success() {
            return Err(Self::response_error("download", response).await);
        }

        response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn delete(&self, file_id: &str) -> Result<()> {
        let response = self
            .http_client
            .delete(format!("{API_BASE}/resources"))
            .header(AUTHORIZATION, format!("OAuth {}", self.api_token))
            .query(&[("path", file_id), ("permanently", "true")])
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if response.status().is_success()
            || response.status() == StatusCode::ACCEPTED
            || response.status() == StatusCode::NOT_FOUND
        {
            return Ok(());
        }

        Err(Self::response_error("delete", response).await)
    }

    async fn quota(&self) -> Result<Quota> {
        let json = self.get_json("", &[]).await?;
        Ok(Quota {
            used_bytes: json.get("used_space").and_then(Value::as_u64).unwrap_or(0),
            total_bytes: json.get("total_space").and_then(Value::as_u64).unwrap_or(0),
        })
    }

    async fn ping(&self) -> Result<bool> {
        let response = self
            .http_client
            .get(format!("{API_BASE}/resources?path={APP_DIR}"))
            .header(AUTHORIZATION, format!("OAuth {}", self.api_token))
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if response.status() == StatusCode::UNAUTHORIZED
            || response.status() == StatusCode::FORBIDDEN
        {
            return Err(Self::response_error("ping", response).await);
        }

        Ok(response.status().is_success() || response.status() == StatusCode::NOT_FOUND)
    }
}

#[cfg(test)]
mod tests {
    use super::YandexDiskProvider;

    #[test]
    fn validate_token_trims_non_empty_token() {
        assert_eq!(
            YandexDiskProvider::validate_token(" token-value \n".to_string()).unwrap(),
            "token-value"
        );
    }

    #[test]
    fn validate_token_rejects_empty_token() {
        assert!(YandexDiskProvider::validate_token(" \n".to_string()).is_err());
    }
}
