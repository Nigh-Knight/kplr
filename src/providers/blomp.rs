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
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "blomp";
const SECRET_FILE: &str = "blomp.json";
const ENV_EMAIL: &str = "KEPLR_BLOMP_EMAIL";
const ENV_PASSWORD: &str = "KEPLR_BLOMP_PASSWORD";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct BlompSecrets {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
}

#[derive(Debug, Deserialize)]
struct HelperResponse {
    ok: bool,
    #[serde(default)]
    error: String,
    #[serde(default)]
    file_id: String,
    #[serde(default)]
    used_bytes: u64,
    #[serde(default)]
    total_bytes: u64,
}

pub struct BlompProvider {
    email: String,
    password: String,
}

impl BlompProvider {
    pub async fn new() -> Result<Self> {
        Self::from_secrets(load_secret_async(SECRET_FILE).await?)
    }

    fn from_secrets(secrets: BlompSecrets) -> Result<Self> {
        if secrets.email.trim().is_empty() || secrets.password.is_empty() {
            return Err(KeplrError::AuthFailed {
                provider: PROVIDER_NAME.to_string(),
            });
        }

        Ok(Self {
            email: secrets.email,
            password: secrets.password,
        })
    }

    pub async fn authenticate() -> Result<Self> {
        if let Ok(provider) = Self::new().await {
            provider.verify_access().await?;
            return Ok(provider);
        }

        let secrets = Self::prompt_or_load_secrets()?;
        let provider = Self::from_secrets(secrets.clone())?;
        provider.verify_access().await?;
        save_secret_async(SECRET_FILE, &secrets).await?;
        Ok(provider)
    }

    fn prompt_or_load_secrets() -> Result<BlompSecrets> {
        match (
            std::env::var(ENV_EMAIL).ok(),
            std::env::var(ENV_PASSWORD).ok(),
        ) {
            (Some(email), Some(password)) => Ok(BlompSecrets { email, password }),
            _ => Self::prompt_for_credentials(),
        }
    }

    fn prompt_for_credentials() -> Result<BlompSecrets> {
        let theme = ColorfulTheme::default();
        let email: String = Input::with_theme(&theme)
            .with_prompt("Blomp email")
            .interact_text()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;
        let password = Password::with_theme(&theme)
            .with_prompt("Blomp password")
            .interact()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;

        Ok(BlompSecrets { email, password })
    }

    async fn verify_access(&self) -> Result<()> {
        self.run_helper(["ping"]).await.map(|_| ())
    }

    async fn run_helper<I, S>(&self, args: I) -> Result<HelperResponse>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let helper_path = Self::helper_path();
        let mut command = Command::new("python3");
        command
            .arg(helper_path)
            .args(args.into_iter().map(|arg| arg.as_ref().to_string()))
            .env(ENV_EMAIL, &self.email)
            .env(ENV_PASSWORD, &self.password)
            .stdin(Stdio::null());

        let output = command.output().await.map_err(|err| {
            Self::provider_error(format!("failed to run Blomp helper with python3: {err}"))
        })?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let response = serde_json::from_str::<HelperResponse>(stdout.trim()).map_err(|err| {
            Self::provider_error(format!(
                "invalid Blomp helper response: {err}: {}",
                stdout.trim()
            ))
        })?;

        if output.status.success() && response.ok {
            return Ok(response);
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = if !response.error.trim().is_empty() {
            response.error
        } else if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            "unknown Blomp helper failure".to_string()
        };

        Err(Self::provider_error(detail))
    }

    fn helper_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("scripts")
            .join("blomp_helper.py")
    }

    async fn write_temp_file(&self, file_name: &str, data: &[u8]) -> Result<PathBuf> {
        let sanitized = Path::new(file_name)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or("fragment.bin");
        let path = std::env::temp_dir().join(format!("keplr-blomp-{}-{sanitized}", Uuid::new_v4()));
        tokio::fs::write(&path, data)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        Ok(path)
    }

    fn provider_error(message: String) -> KeplrError {
        KeplrError::Provider {
            provider: PROVIDER_NAME.to_string(),
            message,
        }
    }
}

#[async_trait]
impl CloudProvider for BlompProvider {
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
        let response = self
            .run_helper(["upload", temp_path.to_string_lossy().as_ref(), file_name])
            .await;
        let _ = tokio::fs::remove_file(&temp_path).await;

        let response = response?;
        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        Ok(response.file_id)
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let temp_path = std::env::temp_dir().join(format!("keplr-blomp-dl-{}", Uuid::new_v4()));
        self.run_helper(["download", file_id, temp_path.to_string_lossy().as_ref()])
            .await?;
        let bytes = tokio::fs::read(&temp_path)
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        let _ = tokio::fs::remove_file(&temp_path).await;
        Ok(bytes)
    }

    async fn delete(&self, file_id: &str) -> Result<()> {
        self.run_helper(["delete", file_id]).await.map(|_| ())
    }

    async fn quota(&self) -> Result<Quota> {
        let response = self.run_helper(["quota"]).await?;
        Ok(Quota {
            used_bytes: response.used_bytes,
            total_bytes: response.total_bytes,
        })
    }

    async fn ping(&self) -> Result<bool> {
        self.run_helper(["ping"]).await.map(|_| true)
    }
}

#[cfg(test)]
mod tests {
    use super::BlompProvider;

    #[test]
    fn helper_path_points_to_script() {
        assert!(BlompProvider::helper_path().ends_with("scripts/blomp_helper.py"));
    }
}
