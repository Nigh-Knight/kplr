pub mod dropbox;
pub mod google_drive;
pub mod onedrive;
pub mod trait_def;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use crate::error::{KeplrError, Result};

pub use trait_def::*;

pub struct OAuthCallbackListener {
    provider: &'static str,
    ipv4: Option<TcpListener>,
    ipv6: Option<TcpListener>,
}

impl OAuthCallbackListener {
    pub async fn bind(provider: &'static str) -> Result<Self> {
        let ipv4 = TcpListener::bind("127.0.0.1:8080").await.ok();
        let ipv6 = TcpListener::bind("[::1]:8080").await.ok();

        if ipv4.is_none() && ipv6.is_none() {
            return Err(KeplrError::Provider {
                provider: provider.to_string(),
                message: "failed to bind OAuth callback server on localhost:8080".to_string(),
            });
        }

        Ok(Self {
            provider,
            ipv4,
            ipv6,
        })
    }

    pub async fn wait_for_code(self, success_message: &'static str) -> Result<String> {
        match (self.ipv4, self.ipv6) {
            (Some(ipv4), Some(ipv6)) => {
                tokio::select! {
                    result = Self::accept_code(self.provider, ipv4, success_message) => result,
                    result = Self::accept_code(self.provider, ipv6, success_message) => result,
                }
            }
            (Some(listener), None) | (None, Some(listener)) => {
                Self::accept_code(self.provider, listener, success_message).await
            }
            (None, None) => Err(KeplrError::Provider {
                provider: self.provider.to_string(),
                message: "OAuth callback listener unavailable".to_string(),
            }),
        }
    }

    async fn accept_code(
        provider: &'static str,
        listener: TcpListener,
        success_message: &'static str,
    ) -> Result<String> {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|err| KeplrError::Provider {
                provider: provider.to_string(),
                message: err.to_string(),
            })?;

        let mut buffer = [0u8; 4096];
        let read = stream
            .read(&mut buffer)
            .await
            .map_err(|err| KeplrError::Provider {
                provider: provider.to_string(),
                message: err.to_string(),
            })?;
        let request = String::from_utf8_lossy(&buffer[..read]);
        let path = request
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .ok_or_else(|| KeplrError::Provider {
                provider: provider.to_string(),
                message: "invalid OAuth callback".to_string(),
            })?;

        let url =
            Url::parse(&format!("http://localhost{path}")).map_err(|err| KeplrError::Provider {
                provider: provider.to_string(),
                message: err.to_string(),
            })?;
        let code = url
            .query_pairs()
            .find(|(key, _)| key == "code")
            .map(|(_, value)| value.into_owned())
            .ok_or_else(|| KeplrError::Provider {
                provider: provider.to_string(),
                message: "missing authorization code".to_string(),
            })?;

        stream
            .write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\n{success_message}\r\n")
                    .as_bytes(),
            )
            .await
            .map_err(|err| KeplrError::Provider {
                provider: provider.to_string(),
                message: err.to_string(),
            })?;

        Ok(code)
    }
}

pub async fn load_provider(name: &str) -> Result<Box<dyn CloudProvider>> {
    match name {
        "google_drive" => Ok(Box::new(google_drive::GoogleDriveProvider::new().await?)),
        "dropbox" => Ok(Box::new(dropbox::DropboxProvider::new().await?)),
        "onedrive" => Ok(Box::new(onedrive::OneDriveProvider::new().await?)),
        other => Err(KeplrError::Config(format!("unknown provider: {other}"))),
    }
}
