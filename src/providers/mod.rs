pub mod blomp;
pub mod r#box;
pub mod dropbox;
pub mod filen;
pub mod google_drive;
pub mod koofr;
pub mod mediafire;
pub mod mega;
pub mod onedrive;
pub mod trait_def;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use crate::error::{KeplrError, Result};

pub use trait_def::*;

pub fn provider_secret_file(name: &str) -> Result<&'static str> {
    match name {
        "google_drive" => Ok("google.json"),
        "dropbox" => Ok("dropbox.json"),
        "onedrive" => Ok("onedrive.json"),
        "mega" => Ok("mega.json"),
        "box" => Ok("box.json"),
        "mediafire" => Ok("mediafire.json"),
        "blomp" => Ok("blomp.json"),
        "koofr" => Ok("koofr.json"),
        "filen" => Ok("filen.json"),
        other => Err(KeplrError::Config(format!("unknown provider: {other}"))),
    }
}

pub async fn authenticate_provider(name: &str) -> Result<()> {
    match name {
        "google_drive" => {
            google_drive::GoogleDriveProvider::authenticate().await?;
        }
        "dropbox" => {
            dropbox::DropboxProvider::authenticate().await?;
        }
        "onedrive" => {
            onedrive::OneDriveProvider::authenticate().await?;
        }
        "mega" => {
            mega::MegaProvider::authenticate().await?;
        }
        "box" => {
            r#box::BoxProvider::authenticate().await?;
        }
        "mediafire" => {
            mediafire::MediaFireProvider::authenticate().await?;
        }
        "blomp" => {
            blomp::BlompProvider::authenticate().await?;
        }
        "koofr" => {
            koofr::KoofrProvider::authenticate().await?;
        }
        "filen" => {
            filen::FilenProvider::authenticate().await?;
        }
        other => {
            return Err(KeplrError::Config(format!("unknown provider: {other}")));
        }
    }

    Ok(())
}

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
            (Some(ipv4), Some(ipv6)) => loop {
                tokio::select! {
                    result = Self::accept_code(self.provider, &ipv4, success_message) => {
                        if let Some(code) = result? {
                            return Ok(code);
                        }
                    }
                    result = Self::accept_code(self.provider, &ipv6, success_message) => {
                        if let Some(code) = result? {
                            return Ok(code);
                        }
                    }
                }
            },
            (Some(listener), None) | (None, Some(listener)) => loop {
                if let Some(code) =
                    Self::accept_code(self.provider, &listener, success_message).await?
                {
                    return Ok(code);
                }
            },
            (None, None) => Err(KeplrError::Provider {
                provider: self.provider.to_string(),
                message: "OAuth callback listener unavailable".to_string(),
            }),
        }
    }

    async fn accept_code(
        provider: &'static str,
        listener: &TcpListener,
        success_message: &'static str,
    ) -> Result<Option<String>> {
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

        if read == 0 {
            return Ok(None);
        }

        let request = String::from_utf8_lossy(&buffer[..read]);
        let Some(path) = request
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
        else {
            Self::write_response(
                &mut stream,
                "400 Bad Request",
                "text/html; charset=utf-8",
                "Invalid OAuth callback. Return to keplr and try again.",
            )
            .await?;
            return Ok(None);
        };

        let Ok(url) = Url::parse(&format!("http://localhost{path}")) else {
            Self::write_response(
                &mut stream,
                "400 Bad Request",
                "text/html; charset=utf-8",
                "Invalid OAuth callback. Return to keplr and try again.",
            )
            .await?;
            return Ok(None);
        };

        if url.path() != "/callback" {
            Self::write_response(
                &mut stream,
                "404 Not Found",
                "text/html; charset=utf-8",
                "OAuth callback endpoint not found.",
            )
            .await?;
            return Ok(None);
        }

        let Some(code) = url
            .query_pairs()
            .find(|(key, _)| key == "code")
            .map(|(_, value)| value.into_owned())
        else {
            Self::write_response(
                &mut stream,
                "400 Bad Request",
                "text/html; charset=utf-8",
                "Missing authorization code. Return to keplr and try again.",
            )
            .await?;
            return Ok(None);
        };

        Self::write_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            &Self::success_page(success_message),
        )
        .await?;

        Ok(Some(code))
    }

    async fn write_response(
        stream: &mut tokio::net::TcpStream,
        status: &str,
        content_type: &str,
        body: &str,
    ) -> Result<()> {
        stream
            .write_all(
                format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n\r\n{body}\r\n")
                    .as_bytes(),
            )
            .await
            .map_err(|err| KeplrError::Provider {
                provider: "oauth_callback".to_string(),
                message: err.to_string(),
            })
    }

    fn success_page(message: &str) -> String {
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>keplr authentication complete</title></head><body><p>{message}</p><p>This window should close automatically.</p><script>window.close();setTimeout(function(){{document.body.insertAdjacentHTML('beforeend','<p>You can close this tab if it stays open.</p>');}},750);</script></body></html>"
        )
    }
}

pub async fn load_provider(name: &str) -> Result<Box<dyn CloudProvider>> {
    match name {
        "google_drive" => Ok(Box::new(google_drive::GoogleDriveProvider::new().await?)),
        "dropbox" => Ok(Box::new(dropbox::DropboxProvider::new().await?)),
        "onedrive" => Ok(Box::new(onedrive::OneDriveProvider::new().await?)),
        "mega" => Ok(Box::new(mega::MegaProvider::new().await?)),
        "box" => Ok(Box::new(r#box::BoxProvider::new().await?)),
        "mediafire" => Ok(Box::new(mediafire::MediaFireProvider::new().await?)),
        "blomp" => Ok(Box::new(blomp::BlompProvider::new().await?)),
        "koofr" => Ok(Box::new(koofr::KoofrProvider::new().await?)),
        "filen" => Ok(Box::new(filen::FilenProvider::new().await?)),
        other => Err(KeplrError::Config(format!("unknown provider: {other}"))),
    }
}
