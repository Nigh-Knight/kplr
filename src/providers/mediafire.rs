use async_trait::async_trait;
use reqwest::multipart::{Form, Part};
use reqwest::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::{sleep, Duration};

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "mediafire";
const SECRET_FILE: &str = "mediafire.json";
const ENV_TOKEN: &str = "KEPLR_MEDIAFIRE_API_TOKEN";
const MEDIAFIRE_API_BASE: &str = "https://www.mediafire.com/api/1.5";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MediaFireSecrets {
    api_token: String,
}

pub struct MediaFireProvider {
    api_token: String,
    http_client: Client,
}

impl MediaFireProvider {
    pub async fn new() -> Result<Self> {
        let secrets: MediaFireSecrets = load_secret_async(SECRET_FILE).await?;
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
        let secrets = MediaFireSecrets { api_token };
        save_secret_async(SECRET_FILE, &secrets).await?;
        Self::new().await
    }

    async fn get_json(&self, method: &str, params: &[(&str, &str)]) -> Result<Value> {
        let mut request = self
            .http_client
            .get(format!("{MEDIAFIRE_API_BASE}/{method}.php"));
        request = request.query(&[
            ("session_token", self.api_token.as_str()),
            ("response_format", "json"),
        ]);
        for (key, value) in params {
            request = request.query(&[(*key, *value)]);
        }

        let response = request
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        Self::parse_json_response(method, response).await
    }

    async fn post_upload(&self, file_name: &str, data: &[u8]) -> Result<Value> {
        let form = Form::new().part(
            "file",
            Part::bytes(data.to_vec()).file_name(file_name.to_string()),
        );
        let response = self
            .http_client
            .post(format!("{MEDIAFIRE_API_BASE}/upload/simple.php"))
            .query(&[
                ("session_token", self.api_token.as_str()),
                ("response_format", "json"),
            ])
            .multipart(form)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        Self::parse_json_response("upload", response).await
    }

    async fn parse_json_response(operation: &str, response: Response) -> Result<Value> {
        let status = response.status();
        let json = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if !status.is_success() {
            return Err(Self::provider_error(format!(
                "{operation} failed with status {status}: {json}"
            )));
        }

        let result = json
            .get("response")
            .and_then(|response| response.get("result"))
            .and_then(Value::as_str)
            .unwrap_or("Success");
        if result.eq_ignore_ascii_case("Success") {
            Ok(json)
        } else {
            let message = json
                .get("response")
                .and_then(|response| response.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("unknown MediaFire error");
            Err(Self::provider_error(format!(
                "{operation} failed: {message}"
            )))
        }
    }

    async fn resolve_direct_download_url(&self, quick_key: &str) -> Result<String> {
        let json = self
            .get_json(
                "file/get_links",
                &[("quick_key", quick_key), ("link_type", "direct_download")],
            )
            .await?;
        let response = json
            .get("response")
            .ok_or_else(|| Self::provider_error("missing response body".to_string()))?;

        response
            .pointer("/links/0/normal_download")
            .and_then(Value::as_str)
            .or_else(|| {
                response
                    .pointer("/links/0/direct_download")
                    .and_then(Value::as_str)
            })
            .or_else(|| {
                response
                    .pointer("/links/0/links/normal_download")
                    .and_then(Value::as_str)
            })
            .map(str::to_string)
            .ok_or_else(|| Self::provider_error("missing direct download URL".to_string()))
    }

    async fn poll_upload(&self, upload_key: &str) -> Result<String> {
        for _ in 0..20 {
            let json = self
                .get_json("upload/poll_upload", &[("key", upload_key)])
                .await?;
            let response = json
                .get("response")
                .ok_or_else(|| Self::provider_error("missing upload poll response".to_string()))?;

            if let Some(quick_key) = response
                .get("quickkey")
                .and_then(Value::as_str)
                .or_else(|| response.get("filekey").and_then(Value::as_str))
            {
                return Ok(quick_key.to_string());
            }

            sleep(Duration::from_millis(500)).await;
        }

        Err(Self::provider_error(
            "upload polling timed out before MediaFire returned a quick key".to_string(),
        ))
    }

    fn provider_error(message: String) -> KeplrError {
        KeplrError::Provider {
            provider: PROVIDER_NAME.to_string(),
            message,
        }
    }
}

#[async_trait]
impl CloudProvider for MediaFireProvider {
    fn name(&self) -> &str {
        PROVIDER_NAME
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        let json = self.post_upload(file_name, data).await?;
        let upload_key = json
            .pointer("/response/doupload/key")
            .and_then(Value::as_str)
            .or_else(|| json.pointer("/response/key").and_then(Value::as_str))
            .ok_or_else(|| Self::provider_error("missing upload key".to_string()))?;
        let quick_key = self.poll_upload(upload_key).await?;

        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        Ok(quick_key)
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let url = self.resolve_direct_download_url(file_id).await?;
        let response = self
            .http_client
            .get(url)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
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
        self.get_json("file/delete", &[("quick_key", file_id)])
            .await?;
        Ok(())
    }

    async fn quota(&self) -> Result<Quota> {
        let json = self.get_json("user/get_info", &[]).await?;
        let response = json
            .get("response")
            .ok_or_else(|| Self::provider_error("missing quota response".to_string()))?;
        let user_info = response
            .get("user_info")
            .or_else(|| response.get("userinfo"))
            .unwrap_or(response);

        Ok(Quota {
            used_bytes: user_info
                .get("space_used")
                .and_then(Value::as_str)
                .and_then(|value| value.parse::<u64>().ok())
                .or_else(|| user_info.get("space_used").and_then(Value::as_u64))
                .unwrap_or(0),
            total_bytes: user_info
                .get("space_limit")
                .and_then(Value::as_str)
                .and_then(|value| value.parse::<u64>().ok())
                .or_else(|| user_info.get("space_limit").and_then(Value::as_u64))
                .unwrap_or(0),
        })
    }

    async fn ping(&self) -> Result<bool> {
        self.get_json("user/get_info", &[]).await.map(|_| true)
    }
}
