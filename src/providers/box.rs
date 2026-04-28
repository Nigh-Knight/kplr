use async_trait::async_trait;
use reqwest::header::AUTHORIZATION;
use reqwest::multipart::{Form, Part};
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "box";
const SECRET_FILE: &str = "box.json";
const ENV_TOKEN: &str = "KEPLR_BOX_API_TOKEN";
const BOX_API_BASE: &str = "https://api.box.com/2.0";
const BOX_UPLOAD_URL: &str = "https://upload.box.com/api/2.0/files/content";
const APP_FOLDER_NAME: &str = "keplr";
const ROOT_FOLDER_ID: &str = "0";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BoxSecrets {
    api_token: String,
}

pub struct BoxProvider {
    api_token: String,
    http_client: Client,
}

impl BoxProvider {
    pub async fn new() -> Result<Self> {
        let secrets: BoxSecrets = load_secret_async(SECRET_FILE).await?;
        Ok(Self {
            api_token: secrets.api_token,
            http_client: Client::new(),
        })
    }

    pub async fn authenticate() -> Result<Self> {
        if let Ok(provider) = Self::new().await {
            return Ok(provider);
        }

        let api_token = std::env::var(ENV_TOKEN).map_err(|_| KeplrError::AuthFailed {
            provider: PROVIDER_NAME.to_string(),
        })?;
        let secrets = BoxSecrets { api_token };
        save_secret_async(SECRET_FILE, &secrets).await?;
        Self::new().await
    }

    async fn get(&self, url: &str) -> Result<Response> {
        self.http_client
            .get(url)
            .header(AUTHORIZATION, format!("Bearer {}", self.api_token))
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn post_json(&self, url: &str, body: &Value) -> Result<Response> {
        self.http_client
            .post(url)
            .header(AUTHORIZATION, format!("Bearer {}", self.api_token))
            .json(body)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn delete_request(&self, url: &str) -> Result<Response> {
        self.http_client
            .delete(url)
            .header(AUTHORIZATION, format!("Bearer {}", self.api_token))
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn post_multipart(&self, form: Form) -> Result<Response> {
        self.http_client
            .post(BOX_UPLOAD_URL)
            .header(AUTHORIZATION, format!("Bearer {}", self.api_token))
            .multipart(form)
            .send()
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

    async fn ensure_app_folder(&self) -> Result<String> {
        let response = self
            .get(&format!(
                "{BOX_API_BASE}/folders/{ROOT_FOLDER_ID}/items?fields=id,name,type&limit=1000"
            ))
            .await?;
        if !response.status().is_success() {
            return Err(Self::response_error("list folders", response).await);
        }

        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if let Some(folder_id) = json
            .get("entries")
            .and_then(Value::as_array)
            .and_then(|entries| {
                entries.iter().find(|entry| {
                    entry.get("type").and_then(Value::as_str) == Some("folder")
                        && entry.get("name").and_then(Value::as_str) == Some(APP_FOLDER_NAME)
                })
            })
            .and_then(|entry| entry.get("id"))
            .and_then(Value::as_str)
        {
            return Ok(folder_id.to_string());
        }

        let response = self
            .post_json(
                &format!("{BOX_API_BASE}/folders"),
                &serde_json::json!({
                    "name": APP_FOLDER_NAME,
                    "parent": { "id": ROOT_FOLDER_ID }
                }),
            )
            .await?;
        if !response.status().is_success() {
            return Err(Self::response_error("create folder", response).await);
        }

        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        json.get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Self::provider_error("missing folder id in create response".to_string()))
    }

    fn provider_error(message: String) -> KeplrError {
        KeplrError::Provider {
            provider: PROVIDER_NAME.to_string(),
            message,
        }
    }
}

#[async_trait]
impl CloudProvider for BoxProvider {
    fn name(&self) -> &str {
        PROVIDER_NAME
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        let folder_id = self.ensure_app_folder().await?;
        let attributes = serde_json::json!({
            "name": file_name,
            "parent": { "id": folder_id }
        });
        let form = Form::new().text("attributes", attributes.to_string()).part(
            "file",
            Part::bytes(data.to_vec()).file_name(file_name.to_string()),
        );
        let response = self.post_multipart(form).await?;
        if !response.status().is_success() {
            return Err(Self::response_error("upload", response).await);
        }

        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        json.get("entries")
            .and_then(Value::as_array)
            .and_then(|entries| entries.first())
            .and_then(|entry| entry.get("id"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Self::provider_error("missing file id in upload response".to_string()))
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let response = self
            .get(&format!("{BOX_API_BASE}/files/{file_id}/content"))
            .await?;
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
            .delete_request(&format!("{BOX_API_BASE}/files/{file_id}"))
            .await?;
        if response.status().is_success() || response.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }

        Err(Self::response_error("delete", response).await)
    }

    async fn quota(&self) -> Result<Quota> {
        let response = self
            .get(&format!(
                "{BOX_API_BASE}/users/me?fields=space_used,space_amount"
            ))
            .await?;
        if !response.status().is_success() {
            return Err(Self::response_error("quota", response).await);
        }

        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        Ok(Quota {
            used_bytes: json.get("space_used").and_then(Value::as_u64).unwrap_or(0),
            total_bytes: json
                .get("space_amount")
                .and_then(Value::as_u64)
                .unwrap_or(0),
        })
    }

    async fn ping(&self) -> Result<bool> {
        let response = self.get(&format!("{BOX_API_BASE}/users/me")).await?;
        Ok(response.status().is_success())
    }
}
