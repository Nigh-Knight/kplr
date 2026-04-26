use std::process::Command;
use std::sync::Mutex;

use async_trait::async_trait;
use oauth2::basic::BasicClient;
use oauth2::reqwest::async_http_client;
use oauth2::{
    AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken, PkceCodeChallenge, RedirectUrl,
    RefreshToken, TokenResponse, TokenUrl,
};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, OAuthCallbackListener, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const DROPBOX_SECRET_FILE: &str = "dropbox.json";
const DROPBOX_REDIRECT_URI: &str = "http://localhost:8080/callback";
const DROPBOX_AUTH_URL: &str = "https://www.dropbox.com/oauth2/authorize";
const DROPBOX_TOKEN_URL: &str = "https://api.dropboxapi.com/oauth2/token";
const DROPBOX_API_BASE: &str = "https://api.dropboxapi.com/2";
const DROPBOX_CONTENT_API_BASE: &str = "https://content.dropboxapi.com/2";
const DROPBOX_SIMPLE_UPLOAD_LIMIT: usize = 100 * 1024 * 1024;
const DROPBOX_UPLOAD_SESSION_CHUNK_SIZE: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DropboxSecrets {
    app_key: String,
    app_secret: String,
    refresh_token: String,
    access_token: Option<String>,
}

pub struct DropboxProvider {
    access_token: Mutex<String>,
    refresh_token: Mutex<String>,
    app_key: String,
    app_secret: String,
    http_client: Client,
}

impl DropboxProvider {
    pub async fn new() -> Result<Self> {
        let secrets: DropboxSecrets = load_secret_async(DROPBOX_SECRET_FILE).await?;
        let provider = Self {
            access_token: Mutex::new(secrets.access_token.unwrap_or_default()),
            refresh_token: Mutex::new(secrets.refresh_token),
            app_key: secrets.app_key,
            app_secret: secrets.app_secret,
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
        let existing = load_secret_async::<DropboxSecrets>(DROPBOX_SECRET_FILE)
            .await
            .ok();
        let (app_key, app_secret) = match existing {
            Some(secrets) => (secrets.app_key, secrets.app_secret),
            None => {
                let app_key =
                    std::env::var("KEPLR_DROPBOX_APP_KEY").map_err(|_| KeplrError::AuthFailed {
                        provider: "dropbox".to_string(),
                    })?;
                let app_secret = std::env::var("KEPLR_DROPBOX_APP_SECRET").map_err(|_| {
                    KeplrError::AuthFailed {
                        provider: "dropbox".to_string(),
                    }
                })?;
                (app_key, app_secret)
            }
        };

        let oauth_client = Self::oauth_client(&app_key, &app_secret)?;
        let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
        let (auth_url, _csrf_token) = oauth_client
            .authorize_url(CsrfToken::new_random)
            .set_pkce_challenge(pkce_challenge)
            .add_extra_param("token_access_type", "offline")
            .url();

        let callback_listener = OAuthCallbackListener::bind("dropbox").await?;
        let _ = Self::open_browser(auth_url.as_str());
        println!("Open this URL if the browser does not launch:\n{auth_url}");

        let code = callback_listener
            .wait_for_code("Dropbox authentication complete. You can return to keplr.")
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

        let secrets = DropboxSecrets {
            app_key: app_key.clone(),
            app_secret: app_secret.clone(),
            refresh_token,
            access_token: Some(token_response.access_token().secret().to_string()),
        };
        save_secret_async(DROPBOX_SECRET_FILE, &secrets).await?;

        Self::new().await
    }

    fn oauth_client(app_key: &str, app_secret: &str) -> Result<BasicClient> {
        let auth_url = AuthUrl::new(DROPBOX_AUTH_URL.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let token_url = TokenUrl::new(DROPBOX_TOKEN_URL.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let redirect_url = RedirectUrl::new(DROPBOX_REDIRECT_URI.to_string())
            .map_err(|err| Self::provider_error(err.to_string()))?;

        Ok(BasicClient::new(
            ClientId::new(app_key.to_string()),
            Some(ClientSecret::new(app_secret.to_string())),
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

        let oauth_client = Self::oauth_client(&self.app_key, &self.app_secret)?;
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
        let secrets = DropboxSecrets {
            app_key: self.app_key.clone(),
            app_secret: self.app_secret.clone(),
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
        save_secret_async(DROPBOX_SECRET_FILE, &secrets).await
    }

    async fn post_json_with_retry(&self, url: &str, body: Value) -> Result<Response> {
        let token = self.current_access_token()?;
        let response = self
            .http_client
            .post(url)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(&body)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self
                .http_client
                .post(url)
                .header(AUTHORIZATION, format!("Bearer {refreshed}"))
                .json(&body)
                .send()
                .await
                .map_err(|err| Self::provider_error(err.to_string()));
        }

        Ok(response)
    }

    async fn content_post_with_retry(
        &self,
        endpoint: &str,
        api_arg: Value,
        body: Vec<u8>,
    ) -> Result<Response> {
        let token = self.current_access_token()?;
        let response = self
            .content_post_request(&token, endpoint, &api_arg, body.clone())
            .await?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self
                .content_post_request(&refreshed, endpoint, &api_arg, body)
                .await;
        }

        Ok(response)
    }

    async fn content_post_request(
        &self,
        token: &str,
        endpoint: &str,
        api_arg: &Value,
        body: Vec<u8>,
    ) -> Result<Response> {
        self.http_client
            .post(format!("{DROPBOX_CONTENT_API_BASE}/{endpoint}"))
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header("Dropbox-API-Arg", api_arg.to_string())
            .header(CONTENT_TYPE, "application/octet-stream")
            .body(body)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn upload_small_file(&self, file_name: &str, data: &[u8]) -> Result<Response> {
        let api_arg = json!({
            "path": format!("/{file_name}"),
            "mode": "add",
            "autorename": true,
        });

        self.content_post_with_retry("files/upload", api_arg, data.to_vec())
            .await
    }

    async fn upload_large_file(&self, file_name: &str, data: &[u8]) -> Result<Response> {
        let first_chunk_end = data.len().min(DROPBOX_UPLOAD_SESSION_CHUNK_SIZE);
        let start_response = self
            .content_post_with_retry(
                "files/upload_session/start",
                json!({ "close": false }),
                data[..first_chunk_end].to_vec(),
            )
            .await?;
        if !start_response.status().is_success() {
            return Err(Self::response_error("upload session start", start_response).await);
        }

        let start_json = start_response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let session_id = start_json
            .get("session_id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                Self::provider_error("missing session id in upload response".to_string())
            })?
            .to_string();

        let mut offset = first_chunk_end;
        while data.len().saturating_sub(offset) > DROPBOX_UPLOAD_SESSION_CHUNK_SIZE {
            let chunk_end = offset + DROPBOX_UPLOAD_SESSION_CHUNK_SIZE;
            let response = self
                .content_post_with_retry(
                    "files/upload_session/append_v2",
                    json!({
                    "cursor": {
                            "session_id": &session_id,
                            "offset": offset
                        },
                        "close": false
                    }),
                    data[offset..chunk_end].to_vec(),
                )
                .await?;
            if !response.status().is_success() {
                return Err(Self::response_error("upload session append", response).await);
            }
            offset = chunk_end;
        }

        self.content_post_with_retry(
            "files/upload_session/finish",
            json!({
                "cursor": {
                    "session_id": &session_id,
                    "offset": offset
                },
                "commit": {
                    "path": format!("/{file_name}"),
                    "mode": "add",
                    "autorename": true
                }
            }),
            data[offset..].to_vec(),
        )
        .await
    }

    async fn download_with_retry(&self, file_id: &str) -> Result<Response> {
        let token = self.current_access_token()?;
        let response = self.download_request(&token, file_id).await?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self.download_request(&refreshed, file_id).await;
        }

        Ok(response)
    }

    async fn download_request(&self, token: &str, file_id: &str) -> Result<Response> {
        let api_arg = json!({ "path": file_id });

        self.http_client
            .post(format!("{DROPBOX_CONTENT_API_BASE}/files/download"))
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header("Dropbox-API-Arg", api_arg.to_string())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn delete_with_retry(&self, file_id: &str) -> Result<Response> {
        let response = self
            .post_json_with_retry(
                &format!("{DROPBOX_API_BASE}/files/delete_v2"),
                json!({ "path": file_id }),
            )
            .await?;

        Ok(response)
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
            provider: "dropbox".to_string(),
            message,
        }
    }

    fn lock_error() -> KeplrError {
        Self::provider_error("mutex poisoned".to_string())
    }

    async fn response_error(operation: &str, response: Response) -> KeplrError {
        let status = response.status();
        let body = response.text().await.unwrap_or_else(|_| String::new());
        let body = body.trim();
        if body.is_empty() {
            Self::provider_error(format!("{operation} failed with status {status}"))
        } else {
            Self::provider_error(format!("{operation} failed with status {status}: {body}"))
        }
    }
}

#[async_trait]
impl CloudProvider for DropboxProvider {
    fn name(&self) -> &str {
        "dropbox"
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        let response = if data.len() <= DROPBOX_SIMPLE_UPLOAD_LIMIT {
            self.upload_small_file(file_name, data).await?
        } else {
            self.upload_large_file(file_name, data).await?
        };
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
        json.get("path_display")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Self::provider_error("missing file path in upload response".to_string()))
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let response = self.download_with_retry(file_id).await?;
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
        let response = self.delete_with_retry(file_id).await?;
        if response.status().is_success() {
            return Ok(());
        }

        let status = response.status();
        let body = response.text().await.unwrap_or_else(|_| String::new());
        if status == StatusCode::CONFLICT && body.contains("not_found") {
            return Ok(());
        }

        Err(Self::provider_error(format!(
            "delete failed with status {}",
            status
        )))
    }

    async fn quota(&self) -> Result<Quota> {
        let response = self
            .post_json_with_retry(
                &format!("{DROPBOX_API_BASE}/users/get_space_usage"),
                Value::Null,
            )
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

        Ok(Quota {
            used_bytes: json.get("used").and_then(Value::as_u64).unwrap_or(0),
            total_bytes: json
                .get("allocation")
                .and_then(|allocation| allocation.get("allocated"))
                .and_then(Value::as_u64)
                .unwrap_or(0),
        })
    }

    async fn ping(&self) -> Result<bool> {
        let response = self
            .post_json_with_retry(
                &format!("{DROPBOX_API_BASE}/check/user"),
                json!({ "query": "ping" }),
            )
            .await?;
        Ok(response.status().is_success())
    }
}
