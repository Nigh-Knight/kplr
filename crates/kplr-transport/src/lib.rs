//! Bounded development HTTP and path-style S3 stores. Never logs provider data.
//! See README.md for catalog qualification, browser CORS and retry limitations.

#[cfg(target_arch = "wasm32")]
mod browser;
mod config;
mod drive;
mod signing;

pub use drive::{DriveBootstrap, DriveConfig, DriveStore};

use async_trait::async_trait;
use kplr_core::{Error, ObjectStore, PutCondition, Result, StoredObject};
use reqwest::{
    header::{HeaderMap, ETAG, IF_MATCH, IF_NONE_MATCH},
    Client, Method, StatusCode, Url,
};
use std::time::Duration;

pub use config::{dev_config, ConnectionConfig, ProviderConfig};
use config::{invalid, safe_key};
use signing::Credentials;

/// Includes room above Core's 32 MiB file limit for bounded catalog/envelope data.
pub const MAX_OBJECT_BYTES: usize = 40 * 1024 * 1024;
const MAX_ERROR_BYTES: usize = 16 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Guidance only. There are no automatic retries, including on ambiguous writes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RetryClass {
    Never,
    RefreshCredentials,
    ReloadAndResolveConflict,
    /// Reads can retry with backoff; writes must first reconcile remote state.
    BackoffAndReconcileWrites,
}

pub fn retry_class(error: &Error) -> RetryClass {
    match error {
        Error::Unauthorized => RetryClass::RefreshCredentials,
        Error::Conflict => RetryClass::ReloadAndResolveConflict,
        Error::RateLimited | Error::Unavailable => RetryClass::BackoffAndReconcileWrites,
        _ => RetryClass::Never,
    }
}

/// A configured store. Deliberately no Debug to avoid exposing endpoints/credentials.
pub struct HttpStore {
    client: Client,
    endpoint: Url,
    bucket: Option<String>,
    credentials: Option<Credentials>,
}

impl HttpStore {
    pub fn new(config: &ProviderConfig) -> Result<Self> {
        let endpoint = config.validate()?;
        let client = bounded_client()?;
        let credentials = if config.kind == "s3" {
            Some(Credentials {
                access: config
                    .access_key
                    .clone()
                    .ok_or_else(|| invalid("missing S3 access key"))?,
                secret: config
                    .secret_key
                    .clone()
                    .ok_or_else(|| invalid("missing S3 secret key"))?,
                token: config.session_token.clone(),
                region: config
                    .region
                    .clone()
                    .ok_or_else(|| invalid("missing S3 region"))?,
            })
        } else {
            None
        };
        Ok(Self {
            client,
            endpoint,
            bucket: config.bucket.clone(),
            credentials,
        })
    }

    fn object_url(&self, key: &str) -> Result<Url> {
        if !safe_key(key) {
            return Err(invalid("invalid object key"));
        }
        let mut url = self.endpoint.clone();
        let mut path = url.path().trim_end_matches('/').to_owned();
        path.push('/');
        path.push_str(self.bucket.as_deref().unwrap_or("objects"));
        path.push_str("/kplr-v1/");
        path.push_str(key);
        url.set_path(&path);
        Ok(url)
    }

    fn request(
        &self,
        method: Method,
        key: &str,
        body: Vec<u8>,
        condition: PutCondition,
    ) -> Result<reqwest::Request> {
        if body.len() > MAX_OBJECT_BYTES {
            return Err(invalid("object exceeds transport size limit"));
        }
        let url = self.object_url(key)?;
        let mut headers = HeaderMap::new();
        if method == Method::PUT {
            headers.insert("content-type", signing::header("application/octet-stream")?);
        }
        match condition {
            PutCondition::Any => {}
            PutCondition::Absent => {
                headers.insert(IF_NONE_MATCH, signing::header("*")?);
            }
            PutCondition::Match(etag) => {
                validate_etag(&etag)?;
                headers.insert(IF_MATCH, signing::header(&etag)?);
            }
        }
        if let Some(credentials) = &self.credentials {
            signing::sign(
                &method,
                &url,
                &mut headers,
                &body,
                credentials,
                &signing::timestamp(kplr_core::now_ms())?,
            )?;
        }
        let is_put = method == Method::PUT;
        let mut request = self
            .client
            .request(method, url)
            .headers(headers)
            .timeout(REQUEST_TIMEOUT);
        if is_put {
            request = request.body(body);
        }
        request
            .build()
            .map_err(|_| invalid("could not construct object request"))
    }

    async fn execute(&self, request: reqwest::Request) -> Result<WireResponse> {
        execute_bounded(&self.client, request).await
    }
}

fn bounded_client() -> Result<Client> {
    let builder = Client::builder();
    #[cfg(not(target_arch = "wasm32"))]
    let builder = builder
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .referer(false)
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .timeout(REQUEST_TIMEOUT);
    builder
        .build()
        .map_err(|_| invalid("could not construct HTTP client"))
}

async fn execute_bounded(client: &Client, request: reqwest::Request) -> Result<WireResponse> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = client;
        browser::execute(request).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use futures_util::StreamExt;
        let response = client
            .execute(request)
            .await
            .map_err(|_| Error::Unavailable)?;
        let status = response.status();
        let headers = response.headers().clone();
        // Refuse before reading either Location or the redirect body.
        if status.is_redirection() {
            return Err(invalid("object store redirects are forbidden"));
        }
        let limit = if status.is_success() {
            MAX_OBJECT_BYTES
        } else {
            MAX_ERROR_BYTES
        };
        if response
            .content_length()
            .is_some_and(|size| size > limit as u64)
        {
            return if status.is_success() {
                Err(invalid("object exceeds transport size limit"))
            } else {
                Err(map_status(status, &[]))
            };
        }
        let stream = response.bytes_stream();
        futures_util::pin_mut!(stream);
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(_) if !status.is_success() => return Err(map_status(status, &bytes)),
                Err(_) => return Err(Error::Unavailable),
            };
            if chunk.len() > limit - bytes.len() {
                return if status.is_success() {
                    Err(invalid("object exceeds transport size limit"))
                } else {
                    Err(map_status(status, &bytes))
                };
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(WireResponse {
            status,
            headers,
            bytes,
        })
    }
}

pub(crate) struct WireResponse {
    status: StatusCode,
    headers: HeaderMap,
    bytes: Vec<u8>,
}

fn validate_etag(value: &str) -> Result<()> {
    // Single strong quoted ETag only: a comma-list or '*' would weaken exact CAS.
    if value.len() < 2
        || value.len() > 1024
        || !value.starts_with('"')
        || !value.ends_with('"')
        || !value.as_bytes()[1..value.len() - 1]
            .iter()
            .all(|b| (33..=126).contains(b) && *b != b'"')
    {
        return Err(invalid("missing or invalid strong object ETag"));
    }
    Ok(())
}

fn etag(headers: &HeaderMap) -> Result<String> {
    let mut values = headers.get_all(ETAG).iter();
    let value = values
        .next()
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| invalid("missing or invalid strong object ETag"))?;
    if values.next().is_some() {
        return Err(invalid("multiple object ETags"));
    }
    validate_etag(value)?;
    Ok(value.to_owned())
}

/// Only exact, known XML error codes influence classification. Nothing is echoed.
fn map_status(status: StatusCode, bytes: &[u8]) -> Error {
    let code = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.split_once("<Code>"))
        .and_then(|(_, s)| s.split_once("</Code>"))
        .map(|(code, _)| code);
    match status.as_u16() {
        401 | 403 => Error::Unauthorized,
        404 => Error::NotFound,
        409 | 412 => Error::Conflict,
        429 => Error::RateLimited,
        507 => Error::Quota,
        408 | 425 => Error::Unavailable,
        500..=599 => {
            if matches!(code, Some("SlowDown" | "Throttling")) {
                Error::RateLimited
            } else {
                Error::Unavailable
            }
        }
        400 => match code {
            Some(
                "ExpiredToken"
                | "ExpiredTokenException"
                | "TokenRefreshRequired"
                | "InvalidToken"
                | "RequestExpired"
                | "RequestTimeTooSkewed",
            ) => Error::Unauthorized,
            Some("SlowDown" | "Throttling") => Error::RateLimited,
            Some("QuotaExceeded" | "StorageQuotaExceeded" | "AccountQuotaExceeded") => Error::Quota,
            _ => invalid("object store rejected request"),
        },
        300..=399 => invalid("object store redirects are forbidden"),
        _ => invalid("unexpected object store response"),
    }
}

#[async_trait(?Send)]
impl ObjectStore for HttpStore {
    async fn get(&self, key: &str) -> Result<StoredObject> {
        let response = self
            .execute(self.request(Method::GET, key, Vec::new(), PutCondition::Any)?)
            .await?;
        if response.status != StatusCode::OK {
            return Err(map_status(response.status, &response.bytes));
        }
        Ok(StoredObject {
            etag: etag(&response.headers)?,
            bytes: response.bytes,
        })
    }

    async fn put(&self, key: &str, bytes: Vec<u8>, condition: PutCondition) -> Result<String> {
        let response = self
            .execute(self.request(Method::PUT, key, bytes, condition)?)
            .await?;
        if !matches!(response.status.as_u16(), 200 | 201 | 204) {
            return Err(map_status(response.status, &response.bytes));
        }
        etag(&response.headers)
    }

    async fn delete(&self, key: &str) -> Result<()> {
        let response = self
            .execute(self.request(Method::DELETE, key, Vec::new(), PutCondition::Any)?)
            .await?;
        if !matches!(response.status.as_u16(), 200 | 204) {
            return Err(map_status(response.status, &response.bytes));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
