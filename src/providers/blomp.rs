use async_trait::async_trait;
use dialoguer::{theme::ColorfulTheme, Input, Password};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "blomp";
const SECRET_FILE: &str = "blomp.json";
const ENV_EMAIL: &str = "KEPLR_BLOMP_EMAIL";
const ENV_PASSWORD: &str = "KEPLR_BLOMP_PASSWORD";
const ENV_QUOTA_BYTES: &str = "KEPLR_BLOMP_QUOTA_BYTES";
const AUTH_URL: &str = "https://authenticate.blomp.com/v2.0/tokens";
const TENANT_NAME: &str = "storage";
const APP_DIR: &str = "keplr";
const DEFAULT_FREE_QUOTA_BYTES: u64 = 40 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct BlompSecrets {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    quota_bytes: u64,
}

#[derive(Debug, Clone)]
struct SwiftSession {
    token: String,
    storage_url: String,
}

pub struct BlompProvider {
    email: String,
    password: String,
    quota_bytes: u64,
    http_client: Client,
}

impl BlompProvider {
    pub async fn new() -> Result<Self> {
        Self::from_secrets(load_secret_async(SECRET_FILE).await?)
    }

    fn from_secrets(secrets: BlompSecrets) -> Result<Self> {
        if secrets.email.trim().is_empty() || secrets.password.is_empty() {
            return Err(KeplrError::AuthFailed {
                provider: PROVIDER_NAME.to_string(),
            });
        }

        Ok(Self {
            email: secrets.email,
            password: secrets.password,
            quota_bytes: if secrets.quota_bytes == 0 {
                std::env::var(ENV_QUOTA_BYTES)
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(DEFAULT_FREE_QUOTA_BYTES)
            } else {
                secrets.quota_bytes
            },
            http_client: Client::new(),
        })
    }

    pub async fn authenticate() -> Result<Self> {
        if let Ok(provider) = Self::new().await {
            provider.verify_access().await?;
            return Ok(provider);
        }

        let secrets = Self::prompt_or_load_secrets()?;
        let provider = Self::from_secrets(secrets.clone())?;
        provider.verify_access().await?;
        save_secret_async(SECRET_FILE, &secrets).await?;
        Ok(provider)
    }

    fn prompt_or_load_secrets() -> Result<BlompSecrets> {
        match (
            std::env::var(ENV_EMAIL).ok(),
            std::env::var(ENV_PASSWORD).ok(),
        ) {
            (Some(email), Some(password)) => Ok(BlompSecrets {
                email,
                password,
                quota_bytes: std::env::var(ENV_QUOTA_BYTES)
                    .ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(DEFAULT_FREE_QUOTA_BYTES),
            }),
            _ => Self::prompt_for_credentials(),
        }
    }

    fn prompt_for_credentials() -> Result<BlompSecrets> {
        let theme = ColorfulTheme::default();
        let email: String = Input::with_theme(&theme)
            .with_prompt("Blomp email")
            .interact_text()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;
        let password = Password::with_theme(&theme)
            .with_prompt("Blomp password")
            .interact()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;

        Ok(BlompSecrets {
            email,
            password,
            quota_bytes: std::env::var(ENV_QUOTA_BYTES)
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(DEFAULT_FREE_QUOTA_BYTES),
        })
    }

    async fn verify_access(&self) -> Result<()> {
        let session = self.authenticate_swift().await?;
        self.ensure_container_access(&session).await
    }

    async fn authenticate_swift(&self) -> Result<SwiftSession> {
        let body = json!({
            "auth": {
                "tenantName": TENANT_NAME,
                "passwordCredentials": {
                    "username": self.email,
                    "password": self.password,
                }
            }
        });
        let response = self
            .http_client
            .post(AUTH_URL)
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if !response.status().is_success() {
            return Err(Self::response_error("auth", response).await);
        }

        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        let token = json
            .pointer("/access/token/id")
            .and_then(Value::as_str)
            .ok_or_else(|| Self::provider_error("auth response missing token".to_string()))?
            .to_string();
        let storage_url = Self::storage_url_from_auth_response(&json).ok_or_else(|| {
            Self::provider_error("auth response missing Swift storage URL".to_string())
        })?;

        Ok(SwiftSession { token, storage_url })
    }

    fn storage_url_from_auth_response(json: &Value) -> Option<String> {
        json.pointer("/access/serviceCatalog")
            .and_then(Value::as_array)?
            .iter()
            .find(|service| {
                service
                    .get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind == "object-store" || kind == "object_store")
            })
            .and_then(|service| service.get("endpoints"))
            .and_then(Value::as_array)?
            .iter()
            .find_map(|endpoint| {
                endpoint
                    .get("publicURL")
                    .or_else(|| endpoint.get("publicUrl"))
                    .and_then(Value::as_str)
                    .map(|url| url.trim_end_matches('/').to_string())
            })
    }

    async fn ensure_container_access(&self, session: &SwiftSession) -> Result<()> {
        let response = self
            .http_client
            .head(self.container_url(session))
            .headers(Self::token_headers(&session.token)?)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if response.status().is_success() {
            return Ok(());
        }

        if response.status() != StatusCode::NOT_FOUND {
            return Err(Self::response_error("access Swift container", response).await);
        }

        let response = self
            .http_client
            .put(self.container_url(session))
            .headers(Self::token_headers(&session.token)?)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        match response.status() {
            StatusCode::CREATED | StatusCode::ACCEPTED | StatusCode::NO_CONTENT => Ok(()),
            status if status.is_success() => Ok(()),
            _ => Err(Self::response_error("create Swift container", response).await),
        }
    }

    fn token_headers(token: &str) -> Result<HeaderMap> {
        let token = HeaderValue::from_str(token)
            .map_err(|err| Self::provider_error(format!("invalid Swift token: {err}")))?;
        let mut headers = HeaderMap::new();
        headers.insert("X-Auth-Token", token.clone());
        headers.insert("X-Storage-Token", token);
        Ok(headers)
    }

    fn swift_container_name(&self) -> &str {
        self.email.trim()
    }

    fn container_url(&self, session: &SwiftSession) -> String {
        format!(
            "{}/{}",
            session.storage_url,
            encode_path_segment(self.swift_container_name())
        )
    }

    fn object_url(&self, session: &SwiftSession, object_name: &str) -> String {
        format!(
            "{}/{}",
            self.container_url(session),
            encode_path(object_name.trim_start_matches('/'))
        )
    }

    fn object_name_from_file_id(file_id: &str) -> Result<String> {
        let path = file_id.trim_start_matches('/');

        if path.is_empty() {
            return Err(Self::provider_error(
                "missing Blomp object name".to_string(),
            ));
        }

        if path == APP_DIR || path.starts_with(&format!("{APP_DIR}/")) {
            Ok(path.to_string())
        } else {
            Ok(format!("{APP_DIR}/{path}"))
        }
    }

    async fn response_error(operation: &str, response: Response) -> KeplrError {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let body = body.trim();
        if operation == "quota" && status == StatusCode::FORBIDDEN {
            Self::provider_error(
                "quota unavailable: Blomp Swift account endpoint returned 403 Forbidden"
                    .to_string(),
            )
        } else if body.is_empty() {
            Self::provider_error(format!("{operation} failed with status {status}"))
        } else {
            Self::provider_error(format!("{operation} failed with status {status}: {body}"))
        }
    }

    fn quota_from_headers(headers: &HeaderMap) -> Quota {
        let used_bytes = header_u64(headers, "x-account-bytes-used").unwrap_or(0);
        let total_bytes = header_u64(headers, "x-account-meta-quota-bytes")
            .or_else(|| header_u64(headers, "x-account-quota-bytes"))
            .unwrap_or(0);

        Quota {
            used_bytes,
            total_bytes,
        }
    }

    fn quota_from_container_headers(&self, headers: &HeaderMap) -> Quota {
        let used_bytes = header_u64(headers, "x-container-bytes-used").unwrap_or(0);

        Quota {
            used_bytes,
            total_bytes: self.quota_bytes,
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
impl CloudProvider for BlompProvider {
    fn name(&self) -> &str {
        PROVIDER_NAME
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        let session = self.authenticate_swift().await?;
        self.ensure_container_access(&session).await?;
        let object_name = format!("{APP_DIR}/{file_name}");
        let response = self
            .http_client
            .put(self.object_url(&session, &object_name))
            .headers(Self::token_headers(&session.token)?)
            .header(CONTENT_TYPE, "application/octet-stream")
            .body(data.to_vec())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if !response.status().is_success() {
            return Err(Self::response_error("upload", response).await);
        }

        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        Ok(format!("/{APP_DIR}/{file_name}"))
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let session = self.authenticate_swift().await?;
        let object_name = Self::object_name_from_file_id(file_id)?;
        let response = self
            .http_client
            .get(self.object_url(&session, &object_name))
            .headers(Self::token_headers(&session.token)?)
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
        let session = self.authenticate_swift().await?;
        let object_name = Self::object_name_from_file_id(file_id)?;
        let response = self
            .http_client
            .delete(self.object_url(&session, &object_name))
            .headers(Self::token_headers(&session.token)?)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if response.status().is_success() || response.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }

        Err(Self::response_error("delete", response).await)
    }

    async fn quota(&self) -> Result<Quota> {
        let session = self.authenticate_swift().await?;
        let response = self
            .http_client
            .head(&session.storage_url)
            .headers(Self::token_headers(&session.token)?)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if response.status().is_success() {
            let mut quota = Self::quota_from_headers(response.headers());
            if quota.total_bytes == 0 {
                quota.total_bytes = self.quota_bytes;
            }
            return Ok(quota);
        }

        if response.status() != StatusCode::FORBIDDEN {
            return Err(Self::response_error("quota", response).await);
        }

        let container_response = self
            .http_client
            .head(self.container_url(&session))
            .headers(Self::token_headers(&session.token)?)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if !container_response.status().is_success() {
            return Err(Self::response_error("quota fallback", container_response).await);
        }

        Ok(self.quota_from_container_headers(container_response.headers()))
    }

    async fn ping(&self) -> Result<bool> {
        self.verify_access().await.map(|_| true)
    }
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .map(encode_path_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_path_segment(segment: &str) -> String {
    let mut encoded = String::new();
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn header_u64(headers: &HeaderMap, name: &str) -> Option<u64> {
    headers
        .get(name)
        .and_then(|value: &HeaderValue| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
}

#[cfg(test)]
mod tests {
    use reqwest::header::{HeaderMap, HeaderValue};
    use serde_json::json;

    use super::{encode_path, BlompProvider};

    #[test]
    fn storage_url_from_auth_response_reads_object_store_public_url() {
        let json = json!({
            "access": {
                "token": {
                    "id": "token-123"
                },
                "serviceCatalog": [
                    {
                        "type": "object-store",
                        "endpoints": [
                            {
                                "publicURL": "https://swift.example/v1/AUTH_test/"
                            }
                        ]
                    }
                ]
            }
        });

        assert_eq!(
            BlompProvider::storage_url_from_auth_response(&json).as_deref(),
            Some("https://swift.example/v1/AUTH_test")
        );
    }

    #[test]
    fn object_name_uses_keplr_prefix_inside_email_container() {
        assert_eq!(
            BlompProvider::object_name_from_file_id("/keplr/fragment.bin").unwrap(),
            "keplr/fragment.bin"
        );
        assert_eq!(
            BlompProvider::object_name_from_file_id("fragment.bin").unwrap(),
            "keplr/fragment.bin"
        );
    }

    #[test]
    fn encode_path_escapes_each_segment_without_escaping_slashes() {
        assert_eq!(encode_path("folder/a b#.bin"), "folder/a%20b%23.bin");
    }

    #[test]
    fn quota_from_headers_reads_used_and_total_bytes() {
        let mut headers = HeaderMap::new();
        headers.insert("x-account-bytes-used", HeaderValue::from_static("1024"));
        headers.insert(
            "x-account-meta-quota-bytes",
            HeaderValue::from_static("4096"),
        );

        let quota = BlompProvider::quota_from_headers(&headers);

        assert_eq!(quota.used_bytes, 1024);
        assert_eq!(quota.total_bytes, 4096);
    }

    #[test]
    fn quota_from_container_headers_uses_configured_total() {
        let provider = BlompProvider {
            email: "user@example.com".to_string(),
            password: "secret".to_string(),
            quota_bytes: 40,
            http_client: reqwest::Client::new(),
        };
        let mut headers = HeaderMap::new();
        headers.insert("x-container-bytes-used", HeaderValue::from_static("12"));

        let quota = provider.quota_from_container_headers(&headers);

        assert_eq!(quota.used_bytes, 12);
        assert_eq!(quota.total_bytes, 40);
    }
}
