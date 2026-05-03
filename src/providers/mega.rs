use std::env;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use async_trait::async_trait;
use dialoguer::{theme::ColorfulTheme, Input, Password};
use indicatif::{ProgressBar, ProgressStyle};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{delete_secret_async, load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "mega";
const SECRET_FILE: &str = "mega.json";
const ENV_TOKEN: &str = "KEPLR_MEGA_API_TOKEN";
const ENV_EMAIL: &str = "KEPLR_MEGA_EMAIL";
const ENV_PASSWORD: &str = "KEPLR_MEGA_PASSWORD";
const ENV_BIN_DIR: &str = "KEPLR_MEGACMD_BIN_DIR";
const REMOTE_DIR: &str = "/Root/keplr";
const BUILD_PROGRESS_PREFIX: &str = "::keplr-progress::";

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
        Self::from_secrets(secrets)
    }

    fn from_secrets(secrets: MegaSecrets) -> Result<Self> {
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
            provider.ensure_logged_in().await?;
            return Ok(provider);
        }

        let secrets = Self::prompt_or_load_secrets()?;
        let provider = Self::from_secrets(secrets.clone())?;
        if let Err(err) = provider.ensure_logged_in().await {
            let _ = delete_secret_async(SECRET_FILE).await;
            return Err(err);
        }

        save_secret_async(SECRET_FILE, &secrets).await?;
        Ok(provider)
    }

    fn prompt_or_load_secrets() -> Result<MegaSecrets> {
        match (
            std::env::var(ENV_EMAIL).ok(),
            std::env::var(ENV_PASSWORD).ok(),
            std::env::var(ENV_TOKEN).ok(),
        ) {
            (Some(email), Some(password), _) => Ok(MegaSecrets {
                email,
                password,
                api_token: String::new(),
            }),
            (_, _, Some(api_token)) => Ok(MegaSecrets {
                api_token,
                email: String::new(),
                password: String::new(),
            }),
            _ => Self::prompt_for_credentials(),
        }
    }

    fn prompt_for_credentials() -> Result<MegaSecrets> {
        let theme = ColorfulTheme::default();
        let email: String = Input::with_theme(&theme)
            .with_prompt("MEGA email")
            .interact_text()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;
        let password = Password::with_theme(&theme)
            .with_prompt("MEGA password")
            .interact()
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?;

        if email.trim().is_empty() || password.is_empty() {
            return Err(KeplrError::AuthFailed {
                provider: PROVIDER_NAME.to_string(),
            });
        }

        Ok(MegaSecrets {
            email,
            password,
            api_token: String::new(),
        })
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
        let mut whoami = self
            .run_command("mega-whoami", std::iter::empty::<&str>())
            .await?;
        if Self::service_unavailable(&whoami) {
            Self::start_megacmd_server().await?;
            whoami = self
                .run_command("mega-whoami", std::iter::empty::<&str>())
                .await?;
        }

        if whoami.status.success() {
            return Ok(());
        }

        let mut login = self.login_command().await?;
        if Self::service_unavailable(&login) {
            Self::start_megacmd_server().await?;
            login = self.login_command().await?;
        }

        if login.status.success() {
            return Ok(());
        }

        Err(Self::provider_error(format!(
            "login failed: {}",
            Self::command_failure_message(&login)
        )))
    }

    async fn login_command(&self) -> Result<std::process::Output> {
        if let Some(email) = &self.email {
            self.run_command(
                "mega-login",
                [email.as_str(), self.session_or_password.as_str()],
            )
            .await
        } else {
            self.run_command("mega-login", [self.session_or_password.as_str()])
                .await
        }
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
        Self::vendored_command_path(program)
            .or_else(|| Self::path_command_path(program))
            .or_else(|| Self::common_command_path(program))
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

    fn common_command_path(program: &str) -> Option<PathBuf> {
        let mut dirs = vec![
            PathBuf::from("/run/current-system/sw/bin"),
            PathBuf::from("/nix/var/nix/profiles/default/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/opt/homebrew/bin"),
        ];

        if let Ok(home) = env::var("HOME") {
            dirs.push(PathBuf::from(home).join(".nix-profile").join("bin"));
        }

        if let Ok(user) = env::var("USER") {
            dirs.push(
                PathBuf::from("/etc/profiles/per-user")
                    .join(user)
                    .join("bin"),
            );
        }

        dirs.into_iter()
            .map(|dir| dir.join(program))
            .find(|command| command.is_file())
    }

    async fn ensure_megacmd_available() -> Result<()> {
        if Self::required_commands_available() {
            return Ok(());
        }

        let build_script = Self::build_script_path()?;
        let platform = Self::platform_dir_name().to_string();
        let progress = ProgressBar::new_spinner();
        let style = ProgressStyle::with_template("{spinner:.green} {msg} [{elapsed_precise}]")
            .map_err(anyhow::Error::from)
            .map_err(KeplrError::Other)?
            .tick_strings(&[
                "[>                   ]",
                "[=>                  ]",
                "[==>                 ]",
                "[===>                ]",
                "[====>               ]",
                "[=====>              ]",
                "[======>             ]",
                "[=======>            ]",
                "[========>           ]",
                "[=========>          ]",
                "[==========>         ]",
                "[===========>        ]",
                "[============>       ]",
                "[=============>      ]",
                "[==============>     ]",
                "[===============>    ]",
                "[================>   ]",
                "[=================>  ]",
                "[==================> ]",
                "[===================>]",
                "[ ==================>]",
                "[  =================>]",
                "[   ================>]",
                "[    ===============>]",
                "[     ==============>]",
                "[      =============>]",
                "[       ============>]",
                "[        ===========>]",
                "[         ==========>]",
                "[          =========>]",
                "[           ========>]",
                "[            =======>]",
                "[             ======>]",
                "[              =====>]",
                "[               ====>]",
                "[                ===>]",
                "[                 ==>]",
                "[                  =>]",
            ]);
        progress.set_style(style);
        progress.set_message("Installing vendored MEGAcmd");
        progress.enable_steady_tick(std::time::Duration::from_millis(100));

        let output =
            match Self::run_build_script_with_progress(&build_script, &platform, &progress).await {
                Ok(output) => output,
                Err(err) => {
                    progress.finish_and_clear();
                    return Err(err);
                }
            };

        if !output.status.success() {
            progress.finish_and_clear();
            let detail = Self::format_build_failure_with_logs(&output.stdout, &output.stderr).await;
            return Err(Self::provider_error(format!(
                "failed to build vendored MEGAcmd: {detail}"
            )));
        }

        progress.finish_with_message("Vendored MEGAcmd installed");

        if Self::required_commands_available() {
            return Ok(());
        }

        Err(Self::provider_error(
            "vendored MEGAcmd build completed but mega-whoami is still unavailable".to_string(),
        ))
    }

    fn required_commands_available() -> bool {
        [
            "mega-whoami",
            "mega-login",
            "mega-ls",
            "mega-mkdir",
            "mega-put",
            "mega-get",
            "mega-rm",
            "mega-df",
        ]
        .into_iter()
        .all(|program| Self::command_path(program).is_some())
    }

    async fn start_megacmd_server() -> Result<()> {
        if Self::command_path("mega-cmd-server").is_none() {
            return Ok(());
        }

        Command::new(Self::resolve_command_path("mega-cmd-server"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| {
                Self::provider_error(format!("failed to start mega-cmd-server: {err}"))
            })?;

        tokio::time::sleep(std::time::Duration::from_millis(750)).await;
        Ok(())
    }

    fn service_unavailable(output: &std::process::Output) -> bool {
        let message = Self::command_failure_message(output);
        message.contains("Unable to connect to service")
            || message.contains("Please ensure mega-cmd-server is running")
            || message.contains("Failed to create socket")
    }

    fn command_failure_message(output: &std::process::Output) -> String {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            return stderr.trim().to_string();
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        stdout.trim().to_string()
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

    fn vcpkg_manifest_install_log_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("third_party")
            .join("MEGAcmd")
            .join("build")
            .join("build-cmake-Release")
            .join("vcpkg-manifest-install.log")
    }

    async fn run_build_script_with_progress(
        build_script: &Path,
        platform: &str,
        progress: &ProgressBar,
    ) -> Result<std::process::Output> {
        let mut child = Command::new(build_script)
            .arg(platform)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| {
                Self::provider_error(format!("failed to run {}: {err}", build_script.display()))
            })?;

        let stdout = child.stdout.take().ok_or_else(|| {
            Self::provider_error("failed to capture MEGAcmd build stdout".to_string())
        })?;
        let stderr = child.stderr.take().ok_or_else(|| {
            Self::provider_error("failed to capture MEGAcmd build stderr".to_string())
        })?;

        let stdout_progress = progress.clone();
        let stdout_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            let mut captured = Vec::new();

            while let Some(line) = reader
                .next_line()
                .await
                .map_err(|err| KeplrError::Other(anyhow::Error::from(err)))?
            {
                if let Some((_step, _total, message)) = Self::parse_progress_line(&line) {
                    stdout_progress.set_message(message);
                }

                captured.push(line);
            }

            Ok::<Vec<String>, KeplrError>(captured)
        });

        let stderr_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            let mut captured = Vec::new();

            while let Some(line) = reader
                .next_line()
                .await
                .map_err(|err| KeplrError::Other(anyhow::Error::from(err)))?
            {
                captured.push(line);
            }

            Ok::<Vec<String>, KeplrError>(captured)
        });

        let status = child.wait().await.map_err(|err| {
            Self::provider_error(format!(
                "failed while waiting for {}: {err}",
                build_script.display()
            ))
        })?;

        let stdout_lines = stdout_task.await.map_err(|err| {
            Self::provider_error(format!("failed to read MEGAcmd build stdout: {err}"))
        })??;
        let stderr_lines = stderr_task.await.map_err(|err| {
            Self::provider_error(format!("failed to read MEGAcmd build stderr: {err}"))
        })??;

        let stdout = Self::join_output_lines(&stdout_lines);
        let stderr = Self::join_output_lines(&stderr_lines);

        Ok(std::process::Output {
            status,
            stdout,
            stderr,
        })
    }

    fn parse_progress_line(line: &str) -> Option<(u64, u64, String)> {
        let remainder = line.strip_prefix(BUILD_PROGRESS_PREFIX)?;
        let (counts, message) = remainder.split_once(' ')?;
        let (step, total) = counts.split_once('/')?;
        let step = step.parse().ok()?;
        let total = total.parse().ok()?;
        Some((step, total, message.to_string()))
    }

    fn join_output_lines(lines: &[String]) -> Vec<u8> {
        if lines.is_empty() {
            return Vec::new();
        }

        let mut output = lines.join("\n").into_bytes();
        output.push(b'\n');
        output
    }

    fn format_build_failure(stdout: &[u8], stderr: &[u8]) -> String {
        let stderr = String::from_utf8_lossy(stderr);
        let stdout = String::from_utf8_lossy(stdout);
        let stdout_without_markers = stdout
            .lines()
            .filter(|line| !line.starts_with(BUILD_PROGRESS_PREFIX))
            .collect::<Vec<_>>()
            .join("\n");
        let combined = if stderr.trim().is_empty() {
            stdout_without_markers.as_str()
        } else {
            stderr.as_ref()
        };

        if combined.contains("zip and unzip are required") {
            return "zip and unzip are required on PATH to bootstrap vendored MEGAcmd".to_string();
        }

        if combined.contains("curl is required") {
            return "curl is required on PATH to bootstrap vendored MEGAcmd".to_string();
        }

        if combined.contains("tar is required") {
            return "tar is required on PATH to bootstrap vendored MEGAcmd".to_string();
        }

        if combined.contains("ninja or make is required")
            || combined.contains("CMAKE_MAKE_PROGRAM is not set")
        {
            return "a host build tool is required to build vendored MEGAcmd; install `ninja` or `make`".to_string();
        }

        if combined.contains("a C compiler") || combined.contains("CMAKE_C_COMPILER not set") {
            return "a host C compiler is required to build vendored MEGAcmd; install `cc`, `gcc`, or `clang`".to_string();
        }

        if combined.contains("a C++ compiler") || combined.contains("CMAKE_CXX_COMPILER not set") {
            return "a host C++ compiler is required to build vendored MEGAcmd; install `c++`, `g++`, or `clang++`".to_string();
        }

        if combined.contains("Could not find zip") {
            return "zip is required by vcpkg to bootstrap vendored MEGAcmd".to_string();
        }

        let detail = if !stderr.trim().is_empty() {
            stderr.trim()
        } else if !stdout_without_markers.trim().is_empty() {
            stdout_without_markers.trim()
        } else {
            "unknown build failure"
        };

        detail.to_string()
    }

    async fn format_build_failure_with_logs(stdout: &[u8], stderr: &[u8]) -> String {
        let detail = Self::format_build_failure(stdout, stderr);

        if !detail.contains("vcpkg install failed") {
            return detail;
        }

        let log_path = Self::vcpkg_manifest_install_log_path();
        let Ok(log_contents) = tokio::fs::read_to_string(&log_path).await else {
            return detail;
        };

        if log_contents.contains("pkg-config --exists icu-i18n failed")
            || log_contents.contains("No package 'icu-i18n' found")
        {
            return "vcpkg failed during icu pkg-config validation under Nix; the vendored build needs the icu pkg-config check skipped".to_string();
        }

        if log_contents.contains("pkg-config --exists libsodium failed")
            || log_contents.contains("No package 'libsodium' found")
        {
            return "vcpkg failed during libsodium pkg-config validation under Nix; the vendored build needs the libsodium pkg-config check skipped".to_string();
        }

        if log_contents.contains("pkg-config --exists libpcre failed")
            || log_contents.contains("No package 'libpcre' found")
        {
            return "vcpkg failed during pcre pkg-config validation under Nix; the vendored build needs the pcre pkg-config check skipped".to_string();
        }

        if log_contents.contains("error while loading shared libraries: libstdc++.so.6") {
            return "vcpkg failed while running icu build tools: `libstdc++.so.6` was not on the runtime library path".to_string();
        }

        if log_contents.contains("libtoolize failed with exit status")
            || log_contents.contains("Can't exec \"libtoolize\"")
        {
            return "vcpkg failed while bootstrapping libsodium: install `libtool` so `libtoolize` is available".to_string();
        }

        if log_contents.contains("icu requires autoconf from the system package manager") {
            return "vcpkg failed while building icu: install `autoconf` from your system package manager".to_string();
        }

        if log_contents.contains("autoconf automake autoconf-archive") {
            return "vcpkg failed while building icu: install `autoconf`, `automake`, and `autoconf-archive` from your system package manager".to_string();
        }

        if log_contents.contains("linux-libc-dev") || log_contents.contains("linux-headers") {
            return "vcpkg failed while building OpenSSL: install Linux kernel headers such as `linux-libc-dev` or `linux-headers`".to_string();
        }

        detail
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
        let mut labeled_used = None;
        let mut labeled_total = None;

        for line in output.lines() {
            let lower = line.to_ascii_lowercase();
            if lower.contains("used") {
                labeled_used = labeled_used.or_else(|| Self::parse_first_size(line));
            }
            if lower.contains("total") || lower.contains("storage") || lower.contains("limit") {
                labeled_total = labeled_total.or_else(|| Self::parse_largest_size(line));
            }
        }

        if let (Some(used), Some(total)) = (labeled_used, labeled_total) {
            return Quota {
                used_bytes: used,
                total_bytes: total.max(used),
            };
        }

        let sizes = Self::parse_sizes(output);
        match sizes.as_slice() {
            [used, total, ..] => Quota {
                used_bytes: *used,
                total_bytes: (*total).max(*used),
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

    fn parse_first_size(value: &str) -> Option<u64> {
        Self::parse_sizes(value).into_iter().next()
    }

    fn parse_largest_size(value: &str) -> Option<u64> {
        Self::parse_sizes(value).into_iter().max()
    }

    fn parse_sizes(value: &str) -> Vec<u64> {
        let mut sizes = Vec::new();
        let mut parts = value.split_whitespace().peekable();
        while let Some(part) = parts.next() {
            let numeric = part
                .trim_matches(|ch: char| {
                    !(ch.is_ascii_digit() || ch == '.' || ch == ',' || ch == '-')
                })
                .replace(',', "");
            let Ok(number) = numeric.parse::<f64>() else {
                continue;
            };

            let unit = parts
                .peek()
                .map(|part| part.trim_matches(|ch: char| !ch.is_ascii_alphabetic()))
                .unwrap_or_default();
            sizes.push(Self::size_to_bytes(number, unit));
        }
        sizes
    }

    fn size_to_bytes(number: f64, unit: &str) -> u64 {
        let multiplier = match unit.to_ascii_lowercase().as_str() {
            "kb" | "kib" => 1024_f64,
            "mb" | "mib" => 1024_f64.powi(2),
            "gb" | "gib" => 1024_f64.powi(3),
            "tb" | "tib" => 1024_f64.powi(4),
            "pb" | "pib" => 1024_f64.powi(5),
            _ => 1_f64,
        };
        (number * multiplier) as u64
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
        let output = if output.status.success() {
            output
        } else {
            let fallback = self
                .run_logged_in_command("mega-df", std::iter::empty::<&str>())
                .await?;
            if fallback.status.success() {
                fallback
            } else {
                return Err(Self::provider_error(format!(
                    "quota failed: {}",
                    Self::command_failure_message(&fallback)
                )));
            }
        };

        let quota = Self::parse_quota(&String::from_utf8_lossy(&output.stdout));
        if quota.total_bytes == 0 {
            return Err(Self::provider_error(format!(
                "quota output did not include capacity: {}",
                Self::command_failure_message(&output)
            )));
        }

        Ok(quota)
    }

    async fn ping(&self) -> Result<bool> {
        let output = self.run_logged_in_command("mega-ls", [REMOTE_DIR]).await?;
        if output.status.success() {
            return Ok(true);
        }

        let message = Self::command_failure_message(&output);
        Ok(message.contains("Couldn't find")
            || message.contains("No such file")
            || message.contains("ENOENT"))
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
        let dir = tempdir().unwrap();
        let original_path = std::env::var_os("PATH");
        std::env::set_var("PATH", dir.path());
        std::env::remove_var(ENV_BIN_DIR);

        let resolved = MegaProvider::resolve_command_path("keplr-missing-megacmd-command");

        if let Some(path) = original_path {
            std::env::set_var("PATH", path);
        } else {
            std::env::remove_var("PATH");
        }

        assert_eq!(
            resolved,
            std::path::PathBuf::from("keplr-missing-megacmd-command")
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

    #[test]
    fn format_build_failure_reports_missing_build_tool() {
        let message = MegaProvider::format_build_failure(
            b"",
            b"CMake Error: CMake was unable to find a build program corresponding to \"Unix Makefiles\". CMAKE_MAKE_PROGRAM is not set.",
        );

        assert!(message.contains("install `ninja` or `make`"));
    }

    #[test]
    fn format_build_failure_reports_missing_zip() {
        let message =
            MegaProvider::format_build_failure(b"Could not find zip. Please install it.", b"");

        assert!(message.contains("zip"));
    }

    #[test]
    fn parse_progress_line_extracts_stage_information() {
        let parsed = MegaProvider::parse_progress_line("::keplr-progress::3/4 Building MEGAcmd");

        assert_eq!(parsed, Some((3, 4, "Building MEGAcmd".to_string())));
    }

    #[test]
    fn parse_quota_handles_byte_output() {
        let quota = MegaProvider::parse_quota(
            "STORAGE\nUsed: 123456\nTotal: 16106127360\nAvailable: 16106003904\n",
        );

        assert_eq!(quota.used_bytes, 123456);
        assert_eq!(quota.total_bytes, 16106127360);
    }

    #[test]
    fn parse_quota_handles_human_output() {
        let quota = MegaProvider::parse_quota("Storage: 1.5 GB used of 20 GB total");

        assert_eq!(quota.used_bytes, 1_610_612_736);
        assert_eq!(quota.total_bytes, 21_474_836_480);
    }

    #[test]
    fn prompt_or_load_secrets_uses_env_credentials() {
        std::env::set_var("KEPLR_MEGA_EMAIL", "user@example.com");
        std::env::set_var("KEPLR_MEGA_PASSWORD", "secret");
        std::env::remove_var("KEPLR_MEGA_API_TOKEN");

        let secrets = MegaProvider::prompt_or_load_secrets().unwrap();

        std::env::remove_var("KEPLR_MEGA_EMAIL");
        std::env::remove_var("KEPLR_MEGA_PASSWORD");

        assert_eq!(secrets.email, "user@example.com");
        assert_eq!(secrets.password, "secret");
        assert!(secrets.api_token.is_empty());
    }

    #[tokio::test]
    async fn format_build_failure_with_logs_reports_missing_autoconf_tools() {
        let log_path = MegaProvider::vcpkg_manifest_install_log_path();
        let parent = log_path.parent().unwrap();
        tokio::fs::create_dir_all(parent).await.unwrap();
        tokio::fs::write(
            &log_path,
            "icu requires autoconf from the system package manager\n\
             autoconf automake autoconf-archive\n",
        )
        .await
        .unwrap();

        let message = MegaProvider::format_build_failure_with_logs(
            b"",
            b"vcpkg install failed. See logs for more information.",
        )
        .await;

        assert!(message.contains("autoconf"));
        assert!(message.contains("icu"));
    }
}
