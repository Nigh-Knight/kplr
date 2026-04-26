use std::process::Command;
use std::sync::Mutex;

use async_trait::async_trait;
use oauth2::basic::BasicClient;
use oauth2::reqwest::async_http_client;
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, CsrfToken, PkceCodeChallenge, RedirectUrl, RefreshToken,
    Scope, TokenResponse, TokenUrl,
};
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE};
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, OAuthCallbackListener, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const ONEDRIVE_SECRET_FILE: &str = "onedrive.json";
const ONEDRIVE_REDIRECT_URI: &str = "http://localhost:8080/callback";
const ONEDRIVE_AUTH_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const ONEDRIVE_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const ONEDRIVE_API_BASE: &str = "https://graph.microsoft.com/v1.0";
const ONEDRIVE_SCOPES: [&str; 2] = ["Files.ReadWrite.AppFolder", "offline_access"];
const SIMPLE_UPLOAD_LIMIT: usize = 4 * 1024 * 1024;
const UPLOAD_CHUNK_SIZE: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OneDriveSecrets {
    client_id: String,
    refresh_token: String,
    access_token: Option<String>,
}

pub struct OneDriveProvider {
    access_token: Mutex<String>,
    refresh_token: Mutex<String>,
    client_id: String,
    http_client: Client,
}

impl OneDriveProvider {
    pub async fn new() -> Result<Self> {
        let secrets: OneDriveSecrets = load_secret_async(ONEDRIVE_SECRET_FILE).await?;
        let provider = Self {
            access_token: Mutex::new(secrets.access_token.unwrap_or_default()),
            refresh_token: Mutex::new(secrets.refresh_token),
            client_id: secrets.client_id,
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
        let client_id = load_secret_async::<OneDriveSecrets>(ONEDRIVE_SECRET_FILE)
            .await
            .map(|secrets| secrets.client_id)
            .or_else(|_| {
                std::env::var("KEPLR_ONEDRIVE_CLIENT_ID").map_err(|_| KeplrError::AuthFailed {
                    provider: "onedrive".to_string(),
                })
            })?;

        let oauth_client = Self::oauth_client(&client_id)?;
        let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
        let mut auth_request = oauth_client
            .authorize_url(CsrfToken::new_random)
            .set_pkce_challenge(pkce_challenge);

        for scope in ONEDRIVE_SCOPES {
            auth_request = auth_request.add_scope(Scope::new(scope.to_string()));
        }

        let (auth_url, _csrf_token) = auth_request.url();

        let callback_listener = OAuthCallbackListener::bind("onedrive").await?;
        let _ = Self::open_browser(auth_url.as_str());
        println!("Open this URL if the browser does not launch:\n{auth_url}");

        let code = callback_listener
            .wait_for_code("OneDrive authentication complete. You can return to keplr.")
            .await?;
        let token_response = oauth_client
            .exchange_code(AuthorizationCode::new(code))
            .set_pkce_verifier(pkce_verifier)
            .request_async(async_http_client)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        let refresh_token = token_response
            .refresh_token()
            .ok_or_else(|| Self::provider_error("missing refresh token".to_string()))?
            .secret()
            .to_string();

        let secrets = OneDriveSecrets {
            client_id: client_id.clone(),
            refresh_token,
            access_token: Some(token_response.access_token().secret().to_string()),
        };
        save_secret_async(ONEDRIVE_SECRET_FILE, &secrets).await?;

        Self::new().await
    }

    fn oauth_client(client_id: &str) -> Result<BasicClient> {
        let auth_url = AuthUrl::new(ONEDRIVE_AUTH_URL.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let token_url = TokenUrl::new(ONEDRIVE_TOKEN_URL.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let redirect_url = RedirectUrl::new(ONEDRIVE_REDIRECT_URI.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;

        Ok(BasicClient::new(
            ClientId::new(client_id.to_string()),
            None,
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

        let oauth_client = Self::oauth_client(&self.client_id)?;
        let token_response = oauth_client
            .exchange_refresh_token(&RefreshToken::new(refresh_token.clone()))
            .add_scopes(
                ONEDRIVE_SCOPES
                    .iter()
                    .map(|scope| Scope::new((*scope).to_string())),
            )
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
        let secrets = OneDriveSecrets {
            client_id: self.client_id.clone(),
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
        save_secret_async(ONEDRIVE_SECRET_FILE, &secrets).await
    }

    async fn get_with_retry(&self, url: &str) -> Result<Response> {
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

    async fn delete_with_retry(&self, url: &str) -> Result<Response> {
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

    async fn put_with_retry(&self, url: &str, data: &[u8], content_type: &str) -> Result<Response> {
        let token = self.current_access_token()?;
        let response = self.put_request(&token, url, data, content_type).await?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self.put_request(&refreshed, url, data, content_type).await;
        }

        Ok(response)
    }

    async fn put_request(
        &self,
        token: &str,
        url: &str,
        data: &[u8],
        content_type: &str,
    ) -> Result<Response> {
        self.http_client
            .put(url)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header(CONTENT_TYPE, content_type)
            .body(data.to_vec())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn post_json_with_retry(&self, url: &str, body: Value) -> Result<Response> {
        let token = self.current_access_token()?;
        let response = self.post_json_request(&token, url, &body).await?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self.post_json_request(&refreshed, url, &body).await;
        }

        Ok(response)
    }

    async fn post_json_request(&self, token: &str, url: &str, body: &Value) -> Result<Response> {
        self.http_client
            .post(url)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(body)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn create_upload_session(&self, file_name: &str) -> Result<String> {
        let url =
            format!("{ONEDRIVE_API_BASE}/drive/special/approot:/{file_name}:/createUploadSession");
        let response = self
            .post_json_with_retry(
                &url,
                json!({ "item": { "@microsoft.graph.conflictBehavior": "rename" } }),
            )
            .await?;
        if !response.status().is_success() {
            return Err(Self::provider_error(format!(
                "create upload session failed with status {}",
                response.status()
            )));
        }

        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        json.get("uploadUrl")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Self::provider_error("missing uploadUrl".to_string()))
    }

    async fn upload_large_file(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        let upload_url = self.create_upload_session(file_name).await?;
        let total = data.len();
        let mut start = 0usize;
        let mut final_response = None;

        while start < total {
            let mut end = usize::min(start + UPLOAD_CHUNK_SIZE, total);
            if end < total {
                let remainder = (end - start) % UPLOAD_CHUNK_SIZE;
                if remainder != 0 {
                    end -= remainder;
                }
            }
            if end == start {
                end = total;
            }

            let chunk = &data[start..end];
            let response = self
                .http_client
                .put(&upload_url)
                .header(CONTENT_LENGTH, chunk.len() as u64)
                .header(CONTENT_RANGE, format!("bytes {start}-{}/{total}", end - 1))
                .body(chunk.to_vec())
                .send()
                .await
                .map_err(|err| Self::provider_error(err.to_string()))?;

            if !(response.status().is_success() || response.status() == StatusCode::ACCEPTED) {
                return Err(Self::provider_error(format!(
                    "upload session failed with status {}",
                    response.status()
                )));
            }

            final_response = Some(response);
            start = end;
            if let Some(progress) = progress.as_ref() {
                let _ = progress.send(start as u64);
            }
        }

        let response = final_response.ok_or_else(|| {
            Self::provider_error("upload session returned no response".to_string())
        })?;
        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        json.get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Self::provider_error("missing file id in upload response".to_string()))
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
            provider: "onedrive".to_string(),
            message,
        }
    }

    fn lock_error() -> KeplrError {
        Self::provider_error("mutex poisoned".to_string())
    }
}

#[async_trait]
impl CloudProvider for OneDriveProvider {
    fn name(&self) -> &str {
        "onedrive"
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        if data.len() <= SIMPLE_UPLOAD_LIMIT {
            let response = self
                .put_with_retry(
                    &format!("{ONEDRIVE_API_BASE}/drive/special/approot:/{file_name}:/content"),
                    data,
                    "application/octet-stream",
                )
                .await?;
            if !response.status().is_success() {
                return Err(Self::provider_error(format!(
                    "upload failed with status {}",
                    response.status()
                )));
            }

            let json = response
                .json::<Value>()
                .await
                .map_err(|err| Self::provider_error(err.to_string()))?;
            return json
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| {
                    Self::provider_error("missing file id in upload response".to_string())
                })
                .inspect(|_| {
                    if let Some(progress) = progress.as_ref() {
                        let _ = progress.send(data.len() as u64);
                    }
                });
        }

        self.upload_large_file(file_name, data, progress).await
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let response = self
            .get_with_retry(&format!(
                "{ONEDRIVE_API_BASE}/drive/items/{file_id}/content"
            ))
            .await?;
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
            .delete_with_retry(&format!("{ONEDRIVE_API_BASE}/me/drive/items/{file_id}"))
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
        let response = self
            .get_with_retry(&format!("{ONEDRIVE_API_BASE}/drive"))
            .await?;
        if !response.status().is_success() {
            return Err(Self::provider_error(format!(
                "quota failed with status {}",
                response.status()
            )));
        }

        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let quota = json
            .get("quota")
            .ok_or_else(|| Self::provider_error("missing quota".to_string()))?;

        Ok(Quota {
            used_bytes: quota.get("used").and_then(Value::as_u64).unwrap_or(0),
            total_bytes: quota.get("total").and_then(Value::as_u64).unwrap_or(0),
        })
    }

    async fn ping(&self) -> Result<bool> {
        let response = self
            .get_with_retry(&format!("{ONEDRIVE_API_BASE}/me/drive/special/approot"))
            .await?;
        Ok(response.status().is_success())
    }
}
