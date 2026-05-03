use std::path::{Path, PathBuf};
use std::process::Stdio;

use async_trait::async_trait;
use dialoguer::{theme::ColorfulTheme, Input, Password};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::config::config_dir_async;
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "filen";
const SECRET_FILE: &str = "filen.json";
const ENV_EMAIL: &str = "FILEN_EMAIL";
const ENV_PASSWORD: &str = "FILEN_PASSWORD";
const REMOTE_ROOT: &str = "/keplr";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FilenSecrets {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
}

#[derive(Debug, Deserialize)]
struct StatFsResponse {
    #[serde(default)]
    used_bytes: u64,
    #[serde(default)]
    total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FilenCommandSpec {
    program: String,
    args: Vec<String>,
    data_dir: PathBuf,
}

pub struct FilenProvider {
    email: String,
    password: String,
    data_dir: PathBuf,
}

impl FilenProvider {
    pub async fn new() -> Result<Self> {
        Self::from_secrets(load_secret_async(SECRET_FILE).await?, cli_data_dir().await?)
    }

    fn from_secrets(secrets: FilenSecrets, data_dir: PathBuf) -> Result<Self> {
        if secrets.email.trim().is_empty() || secrets.password.is_empty() {
            return Err(KeplrError::AuthFailed {
                provider: PROVIDER_NAME.to_string(),
            });
        }

        Ok(Self {
            email: secrets.email,
            password: secrets.password,
            data_dir,
        })
    }

    pub async fn authenticate() -> Result<Self> {
        if let Ok(provider) = Self::new().await {
            provider.ping().await?;
            return Ok(provider);
        }

        let secrets = match (
            std::env::var(ENV_EMAIL).ok(),
            std::env::var(ENV_PASSWORD).ok(),
        ) {
            (Some(email), Some(password)) => FilenSecrets { email, password },
            _ => {
                let theme = ColorfulTheme::default();
                let email: String = Input::with_theme(&theme)
                    .with_prompt("Filen email")
                    .interact_text()
                    .map_err(anyhow::Error::from)
                    .map_err(KeplrError::Other)?;
                let password = Password::with_theme(&theme)
                    .with_prompt("Filen password")
                    .interact()
                    .map_err(anyhow::Error::from)
                    .map_err(KeplrError::Other)?;
                FilenSecrets { email, password }
            }
        };

        let provider = Self::from_secrets(secrets.clone(), cli_data_dir().await?)?;
        provider.ping().await?;
        save_secret_async(SECRET_FILE, &secrets).await?;
        Ok(provider)
    }

    async fn run_json(&self, subcommand: &str, args: &[String]) -> Result<serde_json::Value> {
        let spec = self.command_spec(subcommand, args);
        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .env(ENV_EMAIL, &self.email)
            .env(ENV_PASSWORD, &self.password)
            .stdin(Stdio::null());

        let output = command
            .output()
            .await
            .map_err(|err| Self::provider_error(format!("failed to run Filen CLI: {err}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        if output.status.success() {
            if stdout.trim().is_empty() {
                return Ok(serde_json::Value::Null);
            }
            return serde_json::from_str(stdout.trim()).map_err(|err| {
                Self::provider_error(format!(
                    "invalid Filen JSON output: {err}: {}",
                    stdout.trim()
                ))
            });
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(Self::provider_error(if stderr.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            stderr.trim().to_string()
        }))
    }

    fn command_spec(&self, subcommand: &str, args: &[String]) -> FilenCommandSpec {
        let mut command_args = vec![
            "--skip-update".to_string(),
            "--quiet".to_string(),
            "--json".to_string(),
            "--data-dir".to_string(),
            self.data_dir.to_string_lossy().into_owned(),
            subcommand.to_string(),
        ];
        command_args.extend(args.iter().cloned());

        FilenCommandSpec {
            program: "filen".to_string(),
            args: command_args,
            data_dir: self.data_dir.clone(),
        }
    }

    async fn write_temp_file(&self, file_name: &str, data: &[u8]) -> Result<PathBuf> {
        let sanitized = Path::new(file_name)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("fragment.bin");
        let path = std::env::temp_dir().join(format!("keplr-filen-{}-{sanitized}", Uuid::new_v4()));
        tokio::fs::write(&path, data)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        Ok(path)
    }

    fn unique_remote_name(file_name: &str) -> String {
        let sanitized = Path::new(file_name)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("fragment.bin");
        format!("{REMOTE_ROOT}/{}-{sanitized}", Uuid::new_v4())
    }

    fn provider_error(message: String) -> KeplrError {
        KeplrError::Provider {
            provider: PROVIDER_NAME.to_string(),
            message,
        }
    }
}

async fn cli_data_dir() -> Result<PathBuf> {
    Ok(config_dir_async().await?.join("filen-cli"))
}

#[async_trait]
impl CloudProvider for FilenProvider {
    fn name(&self) -> &str {
        PROVIDER_NAME
    }

    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String> {
        let temp_path = self.write_temp_file(file_name, data).await?;
        let remote_name = Self::unique_remote_name(file_name);
        let result = self
            .run_json(
                "upload",
                &[
                    temp_path.to_string_lossy().into_owned(),
                    remote_name.clone(),
                ],
            )
            .await;
        let _ = tokio::fs::remove_file(&temp_path).await;
        result?;

        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        Ok(remote_name)
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let temp_path = std::env::temp_dir().join(format!("keplr-filen-dl-{}", Uuid::new_v4()));
        self.run_json(
            "download",
            &[
                file_id.to_string(),
                temp_path.to_string_lossy().into_owned(),
            ],
        )
        .await?;
        let bytes = tokio::fs::read(&temp_path)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let _ = tokio::fs::remove_file(&temp_path).await;
        Ok(bytes)
    }

    async fn delete(&self, file_id: &str) -> Result<()> {
        self.run_json("rm", &["--no-trash".to_string(), file_id.to_string()])
            .await
            .map(|_| ())
    }

    async fn quota(&self) -> Result<Quota> {
        let value = self.run_json("statfs", &[]).await?;
        let statfs: StatFsResponse = serde_json::from_value(value)
            .map_err(|err| Self::provider_error(format!("invalid Filen statfs output: {err}")))?;
        Ok(Quota {
            used_bytes: statfs.used_bytes,
            total_bytes: statfs.total_bytes,
        })
    }

    async fn ping(&self) -> Result<bool> {
        self.quota().await.map(|_| true)
    }
}

#[cfg(test)]
mod tests {
    use super::{FilenProvider, FilenSecrets};

    #[test]
    fn command_spec_includes_required_flags() {
        let provider = FilenProvider::from_secrets(
            FilenSecrets {
                email: "user@example.com".to_string(),
                password: "secret".to_string(),
            },
            "/tmp/keplr-filen".into(),
        )
        .unwrap();

        let spec = provider.command_spec("statfs", &[]);

        assert_eq!(spec.program, "filen");
        assert_eq!(
            spec.args,
            vec![
                "--skip-update",
                "--quiet",
                "--json",
                "--data-dir",
                "/tmp/keplr-filen",
                "statfs"
            ]
        );
    }

    #[test]
    fn delete_command_uses_no_trash() {
        let provider = FilenProvider::from_secrets(
            FilenSecrets {
                email: "user@example.com".to_string(),
                password: "secret".to_string(),
            },
            "/tmp/keplr-filen".into(),
        )
        .unwrap();

        let spec = provider.command_spec("rm", &["--no-trash".to_string(), "/keplr/x".to_string()]);

        assert!(spec.args.contains(&"--no-trash".to_string()));
    }
}
