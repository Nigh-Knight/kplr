use std::process::Command;
use std::sync::Mutex;

use async_trait::async_trait;
use oauth2::basic::BasicClient;
use oauth2::reqwest::async_http_client;
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, RedirectUrl, RefreshToken,
    Scope, TokenResponse, TokenUrl,
};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, OAuthCallbackListener, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const GOOGLE_SECRET_FILE: &str = "google.json";
const GOOGLE_REDIRECT_URI: &str = "http://localhost:8080/callback";
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
const GOOGLE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const GOOGLE_UPLOAD_URL: &str =
    "https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GoogleSecrets {
    client_id: String,
    client_secret: String,
    refresh_token: String,
    access_token: Option<String>,
}

pub struct GoogleDriveProvider {
    access_token: Mutex<String>,
    refresh_token: Mutex<String>,
    client_id: String,
    client_secret: String,
    http_client: Client,
}

impl GoogleDriveProvider {
    pub async fn new() -> Result<Self> {
        let secrets: GoogleSecrets = load_secret_async(GOOGLE_SECRET_FILE).await?;
        let provider = Self {
            access_token: Mutex::new(secrets.access_token.unwrap_or_default()),
            refresh_token: Mutex::new(secrets.refresh_token),
            client_id: secrets.client_id,
            client_secret: secrets.client_secret,
            http_client: Client::new(),
        };

        let access_token = provider.refresh_access_token().await?;
        {
            let mut token = provider
                .access_token
                .lock()
                .map_err(|_| Self::lock_error())?;
            *token = access_token;
        }

        provider.save_secrets().await?;
        Ok(provider)
    }

    pub async fn authenticate() -> Result<Self> {
        let existing = load_secret_async::<GoogleSecrets>(GOOGLE_SECRET_FILE)
            .await
            .ok();
        let (client_id, client_secret) = match existing {
            Some(secrets) => (secrets.client_id, secrets.client_secret),
            None => {
                let client_id = std::env::var("KEPLR_GOOGLE_CLIENT_ID").map_err(|_| {
                    KeplrError::AuthFailed {
                        provider: "google_drive".to_string(),
                    }
                })?;
                let client_secret = std::env::var("KEPLR_GOOGLE_CLIENT_SECRET").map_err(|_| {
                    KeplrError::AuthFailed {
                        provider: "google_drive".to_string(),
                    }
                })?;
                (client_id, client_secret)
            }
        };

        let oauth_client = Self::oauth_client(&client_id, &client_secret)?;
        let (auth_url, _csrf_token) = oauth_client
            .authorize_url(CsrfToken::new_random)
            .add_scope(Scope::new(GOOGLE_SCOPE.to_string()))
            .add_extra_param("access_type", "offline")
            .add_extra_param("prompt", "consent")
            .url();

        let callback_listener = OAuthCallbackListener::bind("google_drive").await?;
        let _ = Self::open_browser(auth_url.as_str());
        println!("Open this URL if the browser does not launch:\n{auth_url}");

        let code = callback_listener
            .wait_for_code("Google authentication complete. You can return to keplr.")
            .await?;
        let token_response = oauth_client
            .exchange_code(AuthorizationCode::new(code))
            .request_async(async_http_client)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        let refresh_token = token_response
            .refresh_token()
            .ok_or_else(|| Self::provider_error("missing refresh token".to_string()))?
            .secret()
            .to_string();

        let secrets = GoogleSecrets {
            client_id: client_id.clone(),
            client_secret: client_secret.clone(),
            refresh_token,
            access_token: Some(token_response.access_token().secret().to_string()),
        };
        save_secret_async(GOOGLE_SECRET_FILE, &secrets).await?;

        Self::new().await
    }

    fn oauth_client(client_id: &str, client_secret: &str) -> Result<BasicClient> {
        let auth_url = AuthUrl::new(GOOGLE_AUTH_URL.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let token_url = TokenUrl::new(GOOGLE_TOKEN_URL.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let redirect_url = RedirectUrl::new(GOOGLE_REDIRECT_URI.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;

        Ok(BasicClient::new(
            ClientId::new(client_id.to_string()),
            Some(ClientSecret::new(client_secret.to_string())),
            auth_url,
            Some(token_url),
        )
        .set_redirect_uri(redirect_url))
    }

    async fn refresh_access_token(&self) -> Result<String> {
        let refresh_token = self
            .refresh_token
            .lock()
            .map_err(|_| Self::lock_error())?
            .clone();

        let oauth_client = Self::oauth_client(&self.client_id, &self.client_secret)?;
        let token_response = oauth_client
            .exchange_refresh_token(&RefreshToken::new(refresh_token.clone()))
            .request_async(async_http_client)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        let access_token = token_response.access_token().secret().to_string();
        let new_refresh_token = token_response
            .refresh_token()
            .map(|token| token.secret().to_string())
            .unwrap_or(refresh_token);

        {
            let mut access = self.access_token.lock().map_err(|_| Self::lock_error())?;
            *access = access_token.clone();
        }
        {
            let mut refresh = self.refresh_token.lock().map_err(|_| Self::lock_error())?;
            *refresh = new_refresh_token;
        }

        self.save_secrets().await?;
        Ok(access_token)
    }

    async fn save_secrets(&self) -> Result<()> {
        let secrets = GoogleSecrets {
            client_id: self.client_id.clone(),
            client_secret: self.client_secret.clone(),
            refresh_token: self
                .refresh_token
                .lock()
                .map_err(|_| Self::lock_error())?
                .clone(),
            access_token: Some(
                self.access_token
                    .lock()
                    .map_err(|_| Self::lock_error())?
                    .clone(),
            ),
        };
        save_secret_async(GOOGLE_SECRET_FILE, &secrets).await
    }

    async fn get_json_with_retry(&self, url: &str) -> Result<Value> {
        let response = self.get_with_retry(url).await?;
        response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn get_with_retry(&self, url: &str) -> Result<reqwest::Response> {
        let token = self.current_access_token()?;
        let response = self
            .http_client
            .get(url)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self
                .http_client
                .get(url)
                .header(AUTHORIZATION, format!("Bearer {refreshed}"))
                .send()
                .await
                .map_err(|err| Self::provider_error(err.to_string()));
        }

        Ok(response)
    }

    async fn delete_with_retry(&self, url: &str) -> Result<reqwest::Response> {
        let token = self.current_access_token()?;
        let response = self
            .http_client
            .delete(url)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self
                .http_client
                .delete(url)
                .header(AUTHORIZATION, format!("Bearer {refreshed}"))
                .send()
                .await
                .map_err(|err| Self::provider_error(err.to_string()));
        }

        Ok(response)
    }

    async fn post_upload_with_retry(
        &self,
        file_name: &str,
        data: &[u8],
    ) -> Result<reqwest::Response> {
        let token = self.current_access_token()?;
        let response = self
            .multipart_upload_request(&token, file_name, data)
            .await?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self
                .multipart_upload_request(&refreshed, file_name, data)
                .await;
        }

        Ok(response)
    }

    async fn multipart_upload_request(
        &self,
        token: &str,
        file_name: &str,
        data: &[u8],
    ) -> Result<reqwest::Response> {
        let boundary = "keplr-google-boundary";
        let metadata = serde_json::json!({
            "name": file_name,
            "parents": ["appDataFolder"],
        });

        let mut body = Vec::new();
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Type: application/json; charset=UTF-8\r\n\r\n");
        body.extend_from_slice(metadata.to_string().as_bytes());
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

        self.http_client
            .post(GOOGLE_UPLOAD_URL)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header(
                CONTENT_TYPE,
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    fn current_access_token(&self) -> Result<String> {
        self.access_token
            .lock()
            .map_err(|_| Self::lock_error())
            .map(|token| token.clone())
    }

    fn open_browser(url: &str) -> std::io::Result<()> {
        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(url).spawn()?;
            return Ok(());
        }

        #[cfg(target_os = "linux")]
        {
            Command::new("xdg-open").arg(url).spawn()?;
            return Ok(());
        }

        #[allow(unreachable_code)]
        Ok(())
    }

    fn provider_error(message: String) -> KeplrError {
        KeplrError::Provider {
            provider: "google_drive".to_string(),
            message,
        }
    }

    fn lock_error() -> KeplrError {
        Self::provider_error("mutex poisoned".to_string())
    }
}

#[async_trait]
impl CloudProvider for GoogleDriveProvider {
    fn name(&self) -> &str {
        "google_drive"
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        let response = self.post_upload_with_retry(file_name, data).await?;
        if !response.status().is_success() {
            return Err(Self::provider_error(format!(
                "upload failed with status {}",
                response.status()
            )));
        }
        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        json.get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Self::provider_error("missing file id in upload response".to_string()))
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let url = format!("{GOOGLE_API_BASE}/files/{file_id}?alt=media");
        let response = self.get_with_retry(&url).await?;
        if !response.status().is_success() {
            return Err(Self::provider_error(format!(
                "download failed with status {}",
                response.status()
            )));
        }

        response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn delete(&self, file_id: &str) -> Result<()> {
        let response = self
            .delete_with_retry(&format!("{GOOGLE_API_BASE}/files/{file_id}"))
            .await?;
        if response.status().is_success() || response.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }

        Err(Self::provider_error(format!(
            "delete failed with status {}",
            response.status()
        )))
    }

    async fn quota(&self) -> Result<Quota> {
        let json = self
            .get_json_with_retry(&format!("{GOOGLE_API_BASE}/about?fields=storageQuota"))
            .await?;
        let quota = json
            .get("storageQuota")
            .ok_or_else(|| Self::provider_error("missing storageQuota".to_string()))?;

        Ok(Quota {
            used_bytes: quota
                .get("usage")
                .and_then(Value::as_str)
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0),
            total_bytes: quota
                .get("limit")
                .and_then(Value::as_str)
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0),
        })
    }

    async fn ping(&self) -> Result<bool> {
        let response = self
            .get_with_retry(&format!("{GOOGLE_API_BASE}/about?fields=user"))
            .await?;
        Ok(response.status().is_success())
    }
}
