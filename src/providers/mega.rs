use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "mega";
const SECRET_FILE: &str = "mega.json";
const ENV_TOKEN: &str = "KEPLR_MEGA_API_TOKEN";
const ENV_EMAIL: &str = "KEPLR_MEGA_EMAIL";
const ENV_PASSWORD: &str = "KEPLR_MEGA_PASSWORD";
const REMOTE_DIR: &str = "/Root/keplr";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct MegaSecrets {
    #[serde(default)]
    api_token: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
}

pub struct MegaProvider {
    session_or_password: String,
    email: Option<String>,
}

impl MegaProvider {
    pub async fn new() -> Result<Self> {
        let secrets: MegaSecrets = load_secret_async(SECRET_FILE).await?;
        if !secrets.email.is_empty() && !secrets.password.is_empty() {
            return Ok(Self {
                session_or_password: secrets.password,
                email: Some(secrets.email),
            });
        }

        if !secrets.api_token.is_empty() {
            return Ok(Self {
                session_or_password: secrets.api_token,
                email: None,
            });
        }

        Err(KeplrError::AuthFailed {
            provider: PROVIDER_NAME.to_string(),
        })
    }

    pub async fn authenticate() -> Result<Self> {
        if let Ok(provider) = Self::new().await {
            return Ok(provider);
        }

        let secrets = match (
            std::env::var(ENV_EMAIL).ok(),
            std::env::var(ENV_PASSWORD).ok(),
            std::env::var(ENV_TOKEN).ok(),
        ) {
            (Some(email), Some(password), _) => MegaSecrets {
                email,
                password,
                api_token: String::new(),
            },
            (_, _, Some(api_token)) => MegaSecrets {
                api_token,
                email: String::new(),
                password: String::new(),
            },
            _ => {
                return Err(KeplrError::AuthFailed {
                    provider: PROVIDER_NAME.to_string(),
                });
            }
        };
        save_secret_async(SECRET_FILE, &secrets).await?;
        Self::new().await
    }

    async fn ensure_remote_dir(&self) -> Result<()> {
        let output = self
            .run_logged_in_command("mega-mkdir", [REMOTE_DIR])
            .await?;

        if output.status.success() {
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("already exists") || stderr.contains("EEXIST") {
            return Ok(());
        }

        Err(Self::provider_error(format!(
            "failed to create remote directory: {}",
            stderr.trim()
        )))
    }

    async fn ensure_logged_in(&self) -> Result<()> {
        let whoami = self
            .run_command("mega-whoami", std::iter::empty::<&str>())
            .await?;
        if whoami.status.success() {
            return Ok(());
        }

        let login = if let Some(email) = &self.email {
            self.run_command(
                "mega-login",
                [email.as_str(), self.session_or_password.as_str()],
            )
            .await?
        } else {
            self.run_command("mega-login", [self.session_or_password.as_str()])
                .await?
        };

        if login.status.success() {
            return Ok(());
        }

        Err(Self::provider_error(format!(
            "login failed: {}",
            String::from_utf8_lossy(&login.stderr).trim()
        )))
    }

    async fn run_logged_in_command<I, S>(
        &self,
        program: &str,
        args: I,
    ) -> Result<std::process::Output>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.ensure_logged_in().await?;
        self.run_command(program, args).await
    }

    async fn run_command<I, S>(&self, program: &str, args: I) -> Result<std::process::Output>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let args_vec = args
            .into_iter()
            .map(|arg| arg.as_ref().to_string())
            .collect::<Vec<_>>();

        let mut command = Command::new(program);
        command.args(&args_vec);

        command.output().await.map_err(|err| {
            Self::provider_error(format!(
                "failed to run {program} (is MEGAcmd installed?): {err}"
            ))
        })
    }

    async fn write_temp_file(&self, file_name: &str, data: &[u8]) -> Result<PathBuf> {
        let sanitized = Path::new(file_name)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("fragment.bin");
        let path = std::env::temp_dir().join(format!("keplr-mega-{}-{sanitized}", Uuid::new_v4()));
        tokio::fs::write(&path, data)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        Ok(path)
    }

    fn parse_quota(output: &str) -> Quota {
        let numbers = output
            .split(|ch: char| !ch.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse::<u64>().ok())
            .collect::<Vec<_>>();

        match numbers.as_slice() {
            [used, total, ..] => Quota {
                used_bytes: *used,
                total_bytes: *total,
            },
            [total] => Quota {
                used_bytes: 0,
                total_bytes: *total,
            },
            _ => Quota {
                used_bytes: 0,
                total_bytes: 0,
            },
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
impl CloudProvider for MegaProvider {
    fn name(&self) -> &str {
        PROVIDER_NAME
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        self.ensure_remote_dir().await?;

        let temp_path = self.write_temp_file(file_name, data).await?;
        let remote_path = format!("{REMOTE_DIR}/{file_name}");
        let output = self
            .run_logged_in_command(
                "mega-put",
                [temp_path.to_string_lossy().as_ref(), remote_path.as_str()],
            )
            .await;
        let _ = tokio::fs::remove_file(&temp_path).await;

        let output = output?;
        if !output.status.success() {
            return Err(Self::provider_error(format!(
                "upload failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }

        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        Ok(remote_path)
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let temp_path = std::env::temp_dir().join(format!("keplr-mega-dl-{}", Uuid::new_v4()));
        let output = self
            .run_logged_in_command("mega-get", [file_id, temp_path.to_string_lossy().as_ref()])
            .await?;

        if !output.status.success() {
            return Err(Self::provider_error(format!(
                "download failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }

        let bytes = tokio::fs::read(&temp_path)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let _ = tokio::fs::remove_file(&temp_path).await;
        Ok(bytes)
    }

    async fn delete(&self, file_id: &str) -> Result<()> {
        let output = self.run_logged_in_command("mega-rm", [file_id]).await?;
        if output.status.success() {
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("No such file") || stderr.contains("ENOENT") {
            return Ok(());
        }

        Err(Self::provider_error(format!(
            "delete failed: {}",
            stderr.trim()
        )))
    }

    async fn quota(&self) -> Result<Quota> {
        let output = self.run_logged_in_command("mega-df", ["--bytes"]).await?;
        if !output.status.success() {
            return Err(Self::provider_error(format!(
                "quota failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }

        Ok(Self::parse_quota(&String::from_utf8_lossy(&output.stdout)))
    }

    async fn ping(&self) -> Result<bool> {
        let output = self.run_logged_in_command("mega-ls", [REMOTE_DIR]).await?;
        Ok(output.status.success())
    }
}
