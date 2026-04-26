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
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const DROPBOX_SECRET_FILE: &str = "dropbox.json";
const DROPBOX_REDIRECT_URI: &str = "http://localhost:8080/callback";
const DROPBOX_AUTH_URL: &str = "https://www.dropbox.com/oauth2/authorize";
const DROPBOX_TOKEN_URL: &str = "https://api.dropboxapi.com/oauth2/token";
const DROPBOX_API_BASE: &str = "https://api.dropboxapi.com/2";
const DROPBOX_CONTENT_API_BASE: &str = "https://content.dropboxapi.com/2";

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

        let _ = Self::open_browser(auth_url.as_str());
        println!("Open this URL if the browser does not launch:\n{auth_url}");

        let code = Self::wait_for_callback().await?;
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

    async fn upload_with_retry(&self, file_name: &str, data: &[u8]) -> Result<Response> {
        let token = self.current_access_token()?;
        let response = self.upload_request(&token, file_name, data).await?;

        if response.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_access_token().await?;
            return self.upload_request(&refreshed, file_name, data).await;
        }

        Ok(response)
    }

    async fn upload_request(&self, token: &str, file_name: &str, data: &[u8]) -> Result<Response> {
        let api_arg = json!({
            "path": format!("/{file_name}"),
            "mode": "add",
            "autorename": true,
        });

        self.http_client
            .post(format!("{DROPBOX_CONTENT_API_BASE}/files/upload"))
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header("Dropbox-API-Arg", api_arg.to_string())
            .header(CONTENT_TYPE, "application/octet-stream")
            .body(data.to_vec())
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))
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

    fn current_access_token(&self) -> Result<String> {
        self.access_token
            .lock()
            .map_err(|_| Self::lock_error())
            .map(|token| token.clone())
    }

    async fn wait_for_callback() -> Result<String> {
        let listener = TcpListener::bind("127.0.0.1:8080")
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        let mut buffer = [0u8; 4096];
        let read = stream
            .read(&mut buffer)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let request = String::from_utf8_lossy(&buffer[..read]);
        let path = request
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .ok_or_else(|| Self::provider_error("invalid OAuth callback".to_string()))?;

        let url = Url::parse(&format!("http://localhost{path}"))
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let code = url
            .query_pairs()
            .find(|(key, _)| key == "code")
            .map(|(_, value)| value.into_owned())
            .ok_or_else(|| Self::provider_error("missing authorization code".to_string()))?;

        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nDropbox authentication complete. You can return to keplr.\r\n",
            )
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        Ok(code)
    }

    fn open_browser(url: &str) -> std::io::Result<()> {
        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(url).spawn()?.wait()?;
            return Ok(());
        }

        #[cfg(target_os = "linux")]
        {
            Command::new("xdg-open").arg(url).spawn()?.wait()?;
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
}

#[async_trait]
impl CloudProvider for DropboxProvider {
    fn name(&self) -> &str {
        "dropbox"
    }

    async fn upload(&self, file_name: &str, data: &[u8]) -> Result<String> {
        let response = self.upload_with_retry(file_name, data).await?;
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

    async fn quota(&self) -> Result<Quota> {
        let response = self
            .post_json_with_retry(
                &format!("{DROPBOX_API_BASE}/users/get_space_usage"),
                json!({}),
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
