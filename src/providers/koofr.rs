use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use dialoguer::{theme::ColorfulTheme, Input, Password};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, Method, Response, StatusCode};
use serde::Deserialize;
use tokio::sync::mpsc::UnboundedSender;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "koofr";
const SECRET_FILE: &str = "koofr.json";
const ENV_APP_PASSWORD: &str = "KEPLR_KOOFR_APP_PASSWORD";
const ENV_LEGACY_API_TOKEN: &str = "KEPLR_KOOFR_API_TOKEN";
const ENV_USERNAME: &str = "KEPLR_KOOFR_USERNAME";
const ENV_PASSWORD: &str = "KEPLR_KOOFR_PASSWORD";
const DAV_ROOT: &str = "https://app.koofr.net/dav/Koofr";
const DAV_ACCOUNT_ROOT: &str = "https://app.koofr.net/dav";
const API_ROOT: &str = "https://app.koofr.net/api/v2";
const APP_DIR: &str = "keplr";
const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
struct KoofrSecrets {
    #[serde(default)]
    api_token: String,
    #[serde(default)]
    app_password: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

pub struct KoofrProvider {
    credentials: String,
    http_client: Client,
}

#[derive(Debug, Clone, Deserialize)]
struct KoofrMountsResponse {
    mounts: Vec<KoofrMount>,
}

#[derive(Debug, Clone, Deserialize)]
struct KoofrMount {
    id: String,
    #[serde(default, rename = "spaceTotal")]
    space_total_mib: u64,
    #[serde(default, rename = "spaceUsed")]
    space_used_mib: u64,
    #[serde(default, rename = "isPrimary")]
    is_primary: bool,
}

impl KoofrProvider {
    pub async fn new() -> Result<Self> {
        Self::from_secrets(&load_secret_async(SECRET_FILE).await?)
    }

    pub async fn authenticate() -> Result<Self> {
        if let Ok(provider) = Self::new().await {
            if provider.verify_access().await.is_ok() {
                return Ok(provider);
            }
        }

        let secrets = Self::prompt_or_load_secrets()?;
        let provider = Self::from_secrets(&secrets)?;
        provider.verify_access().await?;
        save_secret_async(SECRET_FILE, &secrets).await?;
        Ok(provider)
    }

    fn from_secrets(secrets: &KoofrSecrets) -> Result<Self> {
        let password = if !secrets.app_password.is_empty() {
            &secrets.app_password
        } else {
            &secrets.password
        };
        let credentials = if !secrets.username.trim().is_empty() && !password.is_empty() {
            format!("{}:{}", secrets.username.trim(), password)
        } else {
            return Err(KeplrError::AuthFailed {
                provider: PROVIDER_NAME.to_string(),
            });
        };

        Ok(Self {
            credentials,
            http_client: Client::new(),
        })
    }

    fn prompt_or_load_secrets() -> Result<KoofrSecrets> {
        match (
            std::env::var(ENV_USERNAME).ok(),
            std::env::var(ENV_PASSWORD).ok(),
            std::env::var(ENV_APP_PASSWORD)
                .ok()
                .or_else(|| std::env::var(ENV_LEGACY_API_TOKEN).ok()),
        ) {
            (Some(username), Some(password), _) => Ok(KoofrSecrets {
                username,
                password,
                app_password: String::new(),
                api_token: String::new(),
            }),
            (Some(username), _, Some(app_password)) => Ok(KoofrSecrets {
                username,
                password: String::new(),
                app_password,
                api_token: String::new(),
            }),
            _ => Self::prompt_for_credentials(),
        }
    }

    fn prompt_for_credentials() -> Result<KoofrSecrets> {
        let theme = ColorfulTheme::default();
        let username: String = Input::with_theme(&theme)
            .with_prompt("Koofr email")
            .interact_text()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;
        let password = Password::with_theme(&theme)
            .with_prompt("Koofr WebDAV app password")
            .interact()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;

        Ok(KoofrSecrets {
            api_token: String::new(),
            app_password: password,
            username,
            password: String::new(),
        })
    }

    fn auth_header(&self) -> String {
        format!("Basic {}", STANDARD.encode(self.credentials.as_bytes()))
    }

    async fn verify_access(&self) -> Result<()> {
        self.primary_mount().await.map(|_| ())
    }

    async fn ensure_dir(&self) -> Result<()> {
        let response = self
            .http_client
            .request(
                Method::from_bytes(b"MKCOL")
                    .map_err(|err| Self::provider_error(err.to_string()))?,
                format!("{DAV_ROOT}/{APP_DIR}"),
            )
            .header(AUTHORIZATION, self.auth_header())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if response.status().is_success()
            || response.status() == StatusCode::METHOD_NOT_ALLOWED
            || response.status() == StatusCode::CONFLICT
        {
            return Ok(());
        }

        Err(Self::response_error("create directory", response).await)
    }

    async fn propfind_quota_at(&self, url: &str) -> Result<String> {
        let method =
            Method::from_bytes(b"PROPFIND").map_err(|err| Self::provider_error(err.to_string()))?;
        let body = r#"<?xml version="1.0" encoding="utf-8" ?>
<propfind xmlns="DAV:">
  <prop>
    <quota-available-bytes />
    <quota-used-bytes />
  </prop>
</propfind>"#;

        let response = self
            .http_client
            .request(method, url)
            .header(AUTHORIZATION, self.auth_header())
            .header("Depth", "0")
            .header(CONTENT_TYPE, "application/xml; charset=utf-8")
            .body(body)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if !(response.status().is_success() || response.status().as_u16() == 207) {
            return Err(Self::response_error("quota", response).await);
        }

        response
            .text()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn propfind_quota(&self) -> Result<String> {
        for url in [format!("{DAV_ROOT}/"), format!("{DAV_ACCOUNT_ROOT}/")] {
            let xml = self.propfind_quota_at(&url).await?;
            if Self::quota_from_xml(&xml).is_some() {
                return Ok(xml);
            }
        }

        Err(Self::provider_error(
            "quota response did not include used and available bytes".to_string(),
        ))
    }

    async fn primary_mount(&self) -> Result<KoofrMount> {
        let response = self.api_get::<KoofrMountsResponse>("/mounts").await?;
        response.mounts
            .into_iter()
            .find(|mount| mount.is_primary)
            .ok_or_else(|| Self::provider_error("primary Koofr mount not found".to_string()))
    }

    async fn api_quota(&self) -> Result<Quota> {
        let mount = self.primary_mount().await?;
        let details = self
            .api_get::<KoofrMount>(&format!("/mounts/{}", encode_path_segment(&mount.id)))
            .await?;

        Ok(Quota {
            used_bytes: details.space_used_mib.saturating_mul(MIB),
            total_bytes: details.space_total_mib.saturating_mul(MIB),
        })
    }

    async fn api_get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let response = self
            .http_client
            .get(format!("{API_ROOT}{path}"))
            .header(AUTHORIZATION, self.auth_header())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if !response.status().is_success() {
            return Err(Self::response_error(path, response).await);
        }

        response
            .json::<T>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    fn parse_xml_number(xml: &str, tag: &str) -> Option<u64> {
        let local_tag = tag.rsplit(':').next().unwrap_or(tag);
        let mut remainder = xml;

        while let Some(start) = remainder.find('<') {
            remainder = &remainder[start + 1..];
            if remainder.starts_with('/') {
                continue;
            }

            let Some(end) = remainder.find('>') else {
                break;
            };
            let element = &remainder[..end];
            let element_name = element
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .trim_end_matches('/');
            let element_local_name = element_name.rsplit(':').next().unwrap_or(element_name);
            remainder = &remainder[end + 1..];

            if element_local_name != local_tag {
                continue;
            }

            return remainder
                .split('<')
                .next()
                .and_then(|value| value.trim().parse::<u64>().ok());
        }

        None
    }

    fn quota_from_xml(xml: &str) -> Option<Quota> {
        let available = Self::parse_xml_number(xml, "quota-available-bytes")?;
        let used = Self::parse_xml_number(xml, "quota-used-bytes")?;

        Some(Quota {
            used_bytes: used,
            total_bytes: used.saturating_add(available),
        })
    }

    async fn response_error(operation: &str, response: Response) -> KeplrError {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let body = body.trim();
        if body.is_empty() {
            Self::provider_error(format!("{operation} failed with status {status}"))
        } else if status == StatusCode::UNAUTHORIZED {
            Self::provider_error(format!(
                "{operation} failed with status {status}: {body}. Koofr WebDAV requires an app-specific password generated in Koofr Preferences, not your account password"
            ))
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
impl CloudProvider for KoofrProvider {
    fn name(&self) -> &str {
        PROVIDER_NAME
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        self.ensure_dir().await?;

        let encoded_name = encode_path_segment(file_name);
        let remote_path = format!("{DAV_ROOT}/{APP_DIR}/{encoded_name}");
        let response = self
            .http_client
            .put(&remote_path)
            .header(AUTHORIZATION, self.auth_header())
            .body(data.to_vec())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        let response = if response.status() == StatusCode::NOT_FOUND {
            // Directory may not have been created yet (racy MKCOL or stale state); recreate and retry
            self.ensure_dir().await?;
            self.http_client
                .put(&remote_path)
                .header(AUTHORIZATION, self.auth_header())
                .body(data.to_vec())
                .send()
                .await
                .map_err(|err| Self::provider_error(err.to_string()))?
        } else {
            response
        };

        if !response.status().is_success() {
            return Err(Self::response_error("upload", response).await);
        }

        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        Ok(format!("/{APP_DIR}/{encoded_name}"))
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let path = file_id.trim_start_matches('/');
        let response = self
            .http_client
            .get(format!("{DAV_ROOT}/{path}"))
            .header(AUTHORIZATION, self.auth_header())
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
        let path = file_id.trim_start_matches('/');
        let response = self
            .http_client
            .delete(format!("{DAV_ROOT}/{path}"))
            .header(AUTHORIZATION, self.auth_header())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if response.status().is_success() || response.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }

        Err(Self::response_error("delete", response).await)
    }

    async fn quota(&self) -> Result<Quota> {
        match self.api_quota().await {
            Ok(quota) => Ok(quota),
            Err(api_err) => {
                let xml = self.propfind_quota().await?;
                Self::quota_from_xml(&xml).ok_or_else(|| {
                    Self::provider_error(format!(
                        "quota unavailable through Koofr API ({api_err}) or WebDAV"
                    ))
                })
            }
        }
    }

    async fn ping(&self) -> Result<bool> {
        self.verify_access().await.map(|_| true)
    }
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

#[cfg(test)]
mod tests {
    use super::KoofrProvider;

    #[test]
    fn parse_xml_number_handles_namespaces_and_attributes() {
        let xml = r#"
            <d:multistatus xmlns:d="DAV:">
              <d:response>
                <d:propstat>
                  <d:prop>
                    <x:quota-used-bytes xmlns:x="DAV:">123</x:quota-used-bytes>
                    <d:quota-available-bytes data-kind="bytes">456</d:quota-available-bytes>
                  </d:prop>
                </d:propstat>
              </d:response>
            </d:multistatus>
        "#;

        assert_eq!(
            KoofrProvider::parse_xml_number(xml, "quota-used-bytes"),
            Some(123)
        );
        assert_eq!(
            KoofrProvider::parse_xml_number(xml, "quota-available-bytes"),
            Some(456)
        );
    }

    #[test]
    fn quota_from_xml_returns_none_when_quota_properties_are_missing() {
        let xml = r#"
            <d:multistatus xmlns:d="DAV:">
              <d:response>
                <d:propstat>
                  <d:prop />
                  <d:status>HTTP/1.1 404 Not Found</d:status>
                </d:propstat>
              </d:response>
            </d:multistatus>
        "#;

        assert!(KoofrProvider::quota_from_xml(xml).is_none());
    }

    #[test]
    fn quota_from_xml_adds_used_and_available_bytes() {
        let xml = r#"
            <d:multistatus xmlns:d="DAV:">
              <d:response>
                <d:propstat>
                  <d:prop>
                    <d:quota-used-bytes>1024</d:quota-used-bytes>
                    <d:quota-available-bytes>2048</d:quota-available-bytes>
                  </d:prop>
                </d:propstat>
              </d:response>
            </d:multistatus>
        "#;

        let quota = KoofrProvider::quota_from_xml(xml).expect("quota is present");

        assert_eq!(quota.used_bytes, 1024);
        assert_eq!(quota.total_bytes, 3072);
    }

    #[test]
    fn from_secrets_rejects_token_without_username() {
        let secrets = super::KoofrSecrets {
            api_token: "token".to_string(),
            username: String::new(),
            password: String::new(),
            app_password: String::new(),
        };

        assert!(KoofrProvider::from_secrets(&secrets).is_err());
    }

    #[test]
    fn from_secrets_prefers_app_password_for_webdav_basic_auth() {
        let secrets = super::KoofrSecrets {
            api_token: String::new(),
            username: "user@example.com".to_string(),
            password: "account-password".to_string(),
            app_password: "webdav-password".to_string(),
        };

        let provider = KoofrProvider::from_secrets(&secrets).expect("valid credentials");

        assert_eq!(provider.credentials, "user@example.com:webdav-password");
    }

    #[test]
    fn encode_path_segment_escapes_mount_ids() {
        assert_eq!(super::encode_path_segment("abc/123"), "abc%2F123");
    }
}
