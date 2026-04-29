use std::env;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use indicatif::{ProgressBar, ProgressStyle};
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
const ENV_BIN_DIR: &str = "KEPLR_MEGACMD_BIN_DIR";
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
        Self::ensure_megacmd_available().await?;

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

        let mut command = Command::new(Self::resolve_command_path(program));
        command.args(&args_vec);

        command.output().await.map_err(|err| {
            Self::provider_error(format!(
                "failed to run {program} (is MEGAcmd installed?): {err}"
            ))
        })
    }

    fn resolve_command_path(program: &str) -> PathBuf {
        if let Some(command) = Self::command_path(program) {
            return command;
        }

        PathBuf::from(program)
    }

    fn command_path(program: &str) -> Option<PathBuf> {
        Self::vendored_command_path(program).or_else(|| Self::path_command_path(program))
    }

    fn vendored_command_path(program: &str) -> Option<PathBuf> {
        let mut candidates = Vec::new();

        if let Ok(bin_dir) = env::var(ENV_BIN_DIR) {
            let path = PathBuf::from(bin_dir);
            if !path.as_os_str().is_empty() {
                candidates.push(path);
            }
        }

        if let Ok(exe) = env::current_exe() {
            for ancestor in exe.ancestors().skip(1).take(4) {
                candidates.push(ancestor.join("libexec").join("megacmd").join("bin"));
                candidates.push(ancestor.join("vendor").join("megacmd").join("bin"));
                candidates.push(
                    ancestor
                        .join("vendor")
                        .join("megacmd")
                        .join(Self::platform_dir_name())
                        .join("bin"),
                );
            }
        }

        for bin_dir in candidates {
            let command = bin_dir.join(program);
            if command.is_file() {
                return Some(command);
            }
        }

        None
    }

    fn path_command_path(program: &str) -> Option<PathBuf> {
        let paths = env::var_os("PATH")?;

        for dir in env::split_paths(&paths) {
            let command = dir.join(program);
            if command.is_file() {
                return Some(command);
            }
        }

        None
    }

    async fn ensure_megacmd_available() -> Result<()> {
        if Self::command_path("mega-whoami").is_some() {
            return Ok(());
        }

        let build_script = Self::build_script_path()?;
        let platform = Self::platform_dir_name().to_string();
        let progress = ProgressBar::new_spinner();
        progress.set_style(
            ProgressStyle::with_template("{spinner:.green} {msg}")
                .map_err(anyhow::Error::from)
                .map_err(KeplrError::Other)?,
        );
        progress.set_message("Installing vendored MEGAcmd");
        progress.enable_steady_tick(std::time::Duration::from_millis(100));

        let output = Command::new(&build_script)
            .arg(&platform)
            .output()
            .await
            .map_err(|err| {
                progress.finish_and_clear();
                Self::provider_error(format!("failed to run {}: {err}", build_script.display()))
            })?;

        progress.finish_and_clear();

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let detail = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else if !stdout.trim().is_empty() {
                stdout.trim().to_string()
            } else {
                "unknown build failure".to_string()
            };
            return Err(Self::provider_error(format!(
                "failed to build vendored MEGAcmd: {detail}"
            )));
        }

        if Self::command_path("mega-whoami").is_some() {
            return Ok(());
        }

        Err(Self::provider_error(
            "vendored MEGAcmd build completed but mega-whoami is still unavailable".to_string(),
        ))
    }

    fn build_script_path() -> Result<PathBuf> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let script = root.join("scripts").join("build_megacmd.sh");
        let submodule = root.join("third_party").join("MEGAcmd");

        if script.is_file() && submodule.is_dir() {
            return Ok(script);
        }

        Err(Self::provider_error(
            "MEGAcmd is unavailable and no vendored build script was found. Run `git submodule update --init --recursive` and `scripts/build_megacmd.sh`, or install MEGAcmd on PATH.".to_string(),
        ))
    }

    fn platform_dir_name() -> &'static str {
        match env::consts::ARCH {
            "x86_64" => match env::consts::OS {
                "linux" => "linux-x86_64",
                "macos" => "macos-x86_64",
                _ => "unknown",
            },
            "aarch64" => match env::consts::OS {
                "linux" => "linux-aarch64",
                "macos" => "macos-aarch64",
                _ => "unknown",
            },
            _ => "unknown",
        }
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

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::{MegaProvider, ENV_BIN_DIR};

    #[test]
    fn vendored_command_path_uses_override_dir() {
        let dir = tempdir().unwrap();
        let command = dir.path().join("mega-whoami");
        fs::write(&command, b"#!/bin/sh\n").unwrap();

        std::env::set_var(ENV_BIN_DIR, dir.path());
        let resolved = MegaProvider::vendored_command_path("mega-whoami");
        std::env::remove_var(ENV_BIN_DIR);

        assert_eq!(resolved, Some(command));
    }

    #[test]
    fn resolve_command_path_falls_back_to_program_name() {
        std::env::remove_var(ENV_BIN_DIR);
        assert_eq!(
            MegaProvider::resolve_command_path("mega-ls"),
            std::path::PathBuf::from("mega-ls")
        );
    }

    #[test]
    fn path_command_path_returns_none_when_missing() {
        let dir = tempdir().unwrap();
        let original_path = std::env::var_os("PATH");
        std::env::set_var("PATH", dir.path());
        let result = MegaProvider::path_command_path("mega-login");
        if let Some(path) = original_path {
            std::env::set_var("PATH", path);
        } else {
            std::env::remove_var("PATH");
        }

        assert_eq!(result, None);
    }
}
