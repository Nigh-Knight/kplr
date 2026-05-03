use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use dialoguer::{theme::ColorfulTheme, Input, Password};
use rand::{distributions::Alphanumeric, Rng};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, Method, Response};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::Sha1;
use sha2::{Digest, Sha512};
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use crate::error::{KeplrError, Result};
use crate::providers::{CloudProvider, Quota};
use crate::storage::secrets::{load_secret_async, save_secret_async};

const PROVIDER_NAME: &str = "filen";
const SECRET_FILE: &str = "filen.json";
const ENV_EMAIL: &str = "FILEN_EMAIL";
const ENV_PASSWORD: &str = "FILEN_PASSWORD";
const ENV_2FA_CODE: &str = "FILEN_2FA_CODE";
const GATEWAY: &str = "https://gateway.filen.io";
const INGEST: &str = "https://ingest.filen.io";
const EGEST: &str = "https://egest.filen.io";
const APP_DIR: &str = "keplr";
const FILEN_CHUNK_SIZE: usize = 1024 * 1024;
const AUTH_VERSION: u8 = 2;
const FILE_ENCRYPTION_VERSION: u8 = 2;
const METADATA_VERSION_PREFIX: &str = "002";
const DEFAULT_2FA_CODE: &str = "XXXXXX";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FilenSecrets {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    two_factor_code: String,
}

#[derive(Debug, Clone)]
struct FilenSession {
    api_key: String,
    master_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FilenFileId {
    uuid: String,
    bucket: String,
    region: String,
    chunks: u64,
    key: String,
    size: u64,
    version: u8,
}

#[derive(Debug, Deserialize)]
struct AuthInfo {
    #[serde(default)]
    salt: String,
    #[serde(default, rename = "authVersion")]
    auth_version: u8,
}

#[derive(Debug, Deserialize)]
struct LoginResponse {
    #[serde(default, rename = "apiKey")]
    api_key: String,
    #[serde(default, rename = "masterKeys")]
    master_keys: String,
}

#[derive(Debug, Deserialize)]
struct UserInfo {
    #[serde(default, rename = "storageUsed")]
    storage_used: u64,
    #[serde(default, rename = "maxStorage")]
    max_storage: u64,
}

#[derive(Debug, Deserialize)]
struct BaseFolder {
    uuid: String,
}

#[derive(Debug, Deserialize)]
struct ExistsResponse {
    #[serde(default)]
    exists: bool,
    #[serde(default)]
    uuid: String,
}

#[derive(Debug, Deserialize)]
struct UploadResponse {
    bucket: String,
    region: String,
}

pub struct FilenProvider {
    secrets: FilenSecrets,
    http_client: Client,
}

impl FilenProvider {
    pub async fn new() -> Result<Self> {
        Self::from_secrets(load_secret_async(SECRET_FILE).await?)
    }

    fn from_secrets(secrets: FilenSecrets) -> Result<Self> {
        if secrets.email.trim().is_empty() || secrets.password.is_empty() {
            return Err(KeplrError::AuthFailed {
                provider: PROVIDER_NAME.to_string(),
            });
        }

        Ok(Self {
            secrets,
            http_client: Client::new(),
        })
    }

    pub async fn authenticate() -> Result<Self> {
        if let Ok(provider) = Self::new().await {
            if provider.ping().await.is_ok() {
                return Ok(provider);
            }
        }

        let secrets = Self::prompt_or_load_secrets()?;
        let provider = Self::from_secrets(secrets.clone())?;
        provider.ping().await?;
        save_secret_async(SECRET_FILE, &secrets).await?;
        Ok(provider)
    }

    fn prompt_or_load_secrets() -> Result<FilenSecrets> {
        match (
            std::env::var(ENV_EMAIL).ok(),
            std::env::var(ENV_PASSWORD).ok(),
            std::env::var(ENV_2FA_CODE).ok(),
        ) {
            (Some(email), Some(password), two_factor_code) => Ok(FilenSecrets {
                email,
                password,
                two_factor_code: two_factor_code.unwrap_or_else(|| DEFAULT_2FA_CODE.to_string()),
            }),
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
                let two_factor_code =
                    std::env::var(ENV_2FA_CODE).unwrap_or_else(|_| DEFAULT_2FA_CODE.to_string());

                Ok(FilenSecrets {
                    email,
                    password,
                    two_factor_code,
                })
            }
        }
    }

    async fn login(&self) -> Result<FilenSession> {
        let auth_info: AuthInfo = self
            .post_gateway_data(
                "/v3/auth/info",
                &json!({ "email": self.secrets.email.trim() }),
                None,
            )
            .await?;
        if auth_info.auth_version != AUTH_VERSION {
            return Err(Self::provider_error(format!(
                "unsupported Filen auth version {}; only version {AUTH_VERSION} is supported",
                auth_info.auth_version
            )));
        }
        if auth_info.salt.is_empty() {
            return Err(Self::provider_error(
                "auth info response missing password salt".to_string(),
            ));
        }

        let derived = derive_login_material(&self.secrets.password, &auth_info.salt);
        let login: LoginResponse = self
            .post_gateway_data(
                "/v3/login",
                &json!({
                    "email": self.secrets.email.trim(),
                    "password": derived.login_password,
                    "twoFactorCode": self.two_factor_code(),
                    "authVersion": AUTH_VERSION,
                }),
                None,
            )
            .await?;
        if login.api_key.is_empty() {
            return Err(Self::provider_error(
                "login response missing API key".to_string(),
            ));
        }

        let master_key = decrypt_master_keys(&login.master_keys, &derived.master_key)
            .unwrap_or_else(|| derived.master_key.clone());
        Ok(FilenSession {
            api_key: login.api_key,
            master_key,
        })
    }

    fn two_factor_code(&self) -> &str {
        if self.secrets.two_factor_code.trim().is_empty() {
            DEFAULT_2FA_CODE
        } else {
            self.secrets.two_factor_code.trim()
        }
    }

    async fn ensure_app_dir(&self, session: &FilenSession) -> Result<String> {
        let base: BaseFolder = self
            .get_gateway_data("/v3/user/baseFolder", session)
            .await?;
        let name_hashed = hash_file_name(APP_DIR);
        let exists: ExistsResponse = self
            .post_gateway_data(
                "/v3/dir/exists",
                &json!({
                    "parent": base.uuid,
                    "nameHashed": name_hashed,
                }),
                Some(session),
            )
            .await?;
        if exists.exists && !exists.uuid.is_empty() {
            return Ok(exists.uuid);
        }

        let uuid = Uuid::new_v4().to_string();
        let created: Value = self
            .post_gateway_data(
                "/v3/dir/create",
                &json!({
                    "uuid": uuid,
                    "name": encrypt_metadata(APP_DIR, &session.master_key)?,
                    "nameHashed": name_hashed,
                    "parent": base.uuid,
                }),
                Some(session),
            )
            .await?;
        Ok(created
            .get("uuid")
            .and_then(Value::as_str)
            .unwrap_or(&uuid)
            .to_string())
    }

    async fn upload_chunk(
        &self,
        session: &FilenSession,
        file_uuid: &str,
        parent_uuid: &str,
        upload_key: &str,
        index: usize,
        encrypted: Vec<u8>,
    ) -> Result<UploadResponse> {
        let hash = sha512_hex(&encrypted);
        let response = self
            .http_client
            .post(format!("{INGEST}/v3/upload"))
            .query(&[
                ("uuid", file_uuid),
                ("index", &index.to_string()),
                ("parent", parent_uuid),
                ("uploadKey", upload_key),
                ("hash", &hash),
            ])
            .header(AUTHORIZATION, format!("Bearer {}", session.api_key))
            .header(CONTENT_TYPE, "application/octet-stream")
            .body(encrypted)
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        Self::parse_response_data(response, "upload chunk").await
    }

    async fn complete_upload(
        &self,
        session: &FilenSession,
        file_id: &FilenFileId,
        parent_uuid: &str,
        file_name: &str,
        upload_key: &str,
    ) -> Result<()> {
        let file_key = key_string_to_bytes(&file_id.key)?;
        let metadata = json!({
            "name": file_name,
            "size": file_id.size,
            "mime": "application/octet-stream",
            "key": file_id.key,
            "lastModified": chrono::Utc::now().timestamp(),
            "creation": chrono::Utc::now().timestamp(),
        });
        self.post_gateway_data::<Value>(
            "/v3/upload/done",
            &json!({
                "uuid": file_id.uuid,
                "name": encrypt_metadata_with_bytes(file_name, &file_key)?,
                "nameHashed": hash_file_name(file_name),
                "size": encrypt_metadata_with_bytes(&file_id.size.to_string(), &file_key)?,
                "parent": parent_uuid,
                "mime": encrypt_metadata_with_bytes("application/octet-stream", &file_key)?,
                "metadata": encrypt_metadata(&metadata.to_string(), &session.master_key)?,
                "version": FILE_ENCRYPTION_VERSION,
                "chunks": file_id.chunks,
                "rm": random_string(32),
                "uploadKey": upload_key,
            }),
            Some(session),
        )
        .await?;
        Ok(())
    }

    async fn download_chunk(
        &self,
        session: &FilenSession,
        file_id: &FilenFileId,
        index: u64,
    ) -> Result<Vec<u8>> {
        let response = self
            .http_client
            .get(format!(
                "{EGEST}/{}/{}/{}/{}",
                file_id.region, file_id.bucket, file_id.uuid, index
            ))
            .header(AUTHORIZATION, format!("Bearer {}", session.api_key))
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;

        if !response.status().is_success() {
            return Err(Self::response_error("download chunk", response).await);
        }

        response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn get_gateway_data<T: DeserializeOwned>(
        &self,
        path: &str,
        session: &FilenSession,
    ) -> Result<T> {
        self.gateway_data(Method::GET, path, None, Some(session))
            .await
    }

    async fn post_gateway_data<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &Value,
        session: Option<&FilenSession>,
    ) -> Result<T> {
        self.gateway_data(Method::POST, path, Some(body), session)
            .await
    }

    async fn gateway_data<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        session: Option<&FilenSession>,
    ) -> Result<T> {
        let mut request = self
            .http_client
            .request(method, format!("{GATEWAY}{path}"))
            .header(CONTENT_TYPE, "application/json");
        if let Some(session) = session {
            request = request.header(AUTHORIZATION, format!("Bearer {}", session.api_key));
        }
        if let Some(body) = body {
            request = request.json(body);
        }

        let response = request
            .send()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        Self::parse_response_data(response, path).await
    }

    async fn parse_response_data<T: DeserializeOwned>(
        response: Response,
        operation: &str,
    ) -> Result<T> {
        if !response.status().is_success() {
            return Err(Self::response_error(operation, response).await);
        }

        let value = response
            .json::<Value>()
            .await
            .map_err(|err| Self::provider_error(err.to_string()))?;
        if value.get("status").and_then(Value::as_bool) == Some(false) {
            let message = value
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("request failed");
            return Err(Self::provider_error(format!(
                "{operation} failed: {message}"
            )));
        }

        let data = value.get("data").cloned().unwrap_or(value);
        serde_json::from_value(data).map_err(|err| {
            Self::provider_error(format!("{operation} response had unexpected shape: {err}"))
        })
    }

    async fn response_error(operation: &str, response: Response) -> KeplrError {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let body = body.trim();
        if body.is_empty() {
            Self::provider_error(format!("{operation} failed with status {status}"))
        } else {
            Self::provider_error(format!("{operation} failed with status {status}: {body}"))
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
        let session = self.login().await?;
        let parent_uuid = self.ensure_app_dir(&session).await?;
        let file_uuid = Uuid::new_v4().to_string();
        let file_key = random_string(32);
        let upload_key = random_string(32);
        let mut bucket = String::new();
        let mut region = String::new();
        let mut chunks = 0u64;

        for (index, chunk) in data.chunks(FILEN_CHUNK_SIZE).enumerate() {
            let encrypted = encrypt_data(chunk, &file_key)?;
            let uploaded = self
                .upload_chunk(
                    &session,
                    &file_uuid,
                    &parent_uuid,
                    &upload_key,
                    index,
                    encrypted,
                )
                .await?;
            bucket = uploaded.bucket;
            region = uploaded.region;
            chunks += 1;
        }

        let file_id = FilenFileId {
            uuid: file_uuid,
            bucket,
            region,
            chunks,
            key: file_key,
            size: data.len() as u64,
            version: FILE_ENCRYPTION_VERSION,
        };
        self.complete_upload(&session, &file_id, &parent_uuid, file_name, &upload_key)
            .await?;

        if let Some(progress) = progress {
            let _ = progress.send(data.len() as u64);
        }

        serde_json::to_string(&file_id).map_err(|err| Self::provider_error(err.to_string()))
    }

    async fn download(&self, file_id: &str) -> Result<Vec<u8>> {
        let session = self.login().await?;
        let file_id: FilenFileId =
            serde_json::from_str(file_id).map_err(|err| Self::provider_error(err.to_string()))?;
        let mut output = Vec::with_capacity(file_id.size as usize);
        for index in 0..file_id.chunks {
            let encrypted = self.download_chunk(&session, &file_id, index).await?;
            output.extend_from_slice(&decrypt_data(&encrypted, &file_id.key)?);
        }
        output.truncate(file_id.size as usize);
        Ok(output)
    }

    async fn delete(&self, file_id: &str) -> Result<()> {
        let session = self.login().await?;
        let file_id: FilenFileId =
            serde_json::from_str(file_id).map_err(|err| Self::provider_error(err.to_string()))?;
        self.post_gateway_data::<Value>(
            "/v3/file/delete/permanent",
            &json!({ "uuid": file_id.uuid }),
            Some(&session),
        )
        .await?;
        Ok(())
    }

    async fn quota(&self) -> Result<Quota> {
        let session = self.login().await?;
        let info: UserInfo = self.get_gateway_data("/v3/user/info", &session).await?;
        Ok(Quota {
            used_bytes: info.storage_used,
            total_bytes: info.max_storage,
        })
    }

    async fn ping(&self) -> Result<bool> {
        self.quota().await.map(|_| true)
    }
}

struct LoginMaterial {
    login_password: String,
    master_key: String,
}

fn derive_login_material(password: &str, salt: &str) -> LoginMaterial {
    let derived = pbkdf2_hmac_sha512(password.as_bytes(), salt.as_bytes(), 200_000, 64);
    let hex = hex::encode(derived);
    let master_key = hex[..hex.len() / 2].to_string();
    let password_half = &hex[hex.len() / 2..];
    let login_password = sha512_hex(password_half.as_bytes());

    LoginMaterial {
        login_password,
        master_key,
    }
}

fn decrypt_master_keys(encrypted: &str, master_key: &str) -> Option<String> {
    let decrypted = decrypt_metadata(encrypted, master_key).ok()?;
    decrypted
        .split('|')
        .rfind(|key| !key.is_empty())
        .map(str::to_string)
}

fn encrypt_metadata(plaintext: &str, key: &str) -> Result<String> {
    let key = pbkdf2_hmac_sha512(key.as_bytes(), key.as_bytes(), 1, 32);
    encrypt_metadata_with_bytes(plaintext, &key)
}

fn encrypt_metadata_with_bytes(plaintext: &str, key: &[u8]) -> Result<String> {
    if key.len() != 32 {
        return Err(FilenProvider::provider_error(
            "Filen encryption key must be 32 bytes".to_string(),
        ));
    }
    let iv = random_string(12);
    let encrypted = aes_gcm_encrypt(key, iv.as_bytes(), plaintext.as_bytes())?;
    Ok(format!(
        "{METADATA_VERSION_PREFIX}{iv}{}",
        STANDARD.encode(encrypted)
    ))
}

fn decrypt_metadata(encrypted: &str, key: &str) -> Result<String> {
    if !encrypted.starts_with(METADATA_VERSION_PREFIX) || encrypted.len() < 15 {
        return Err(FilenProvider::provider_error(
            "unsupported Filen metadata encryption version".to_string(),
        ));
    }
    let key = pbkdf2_hmac_sha512(key.as_bytes(), key.as_bytes(), 1, 32);
    let iv = &encrypted.as_bytes()[3..15];
    let data = STANDARD
        .decode(&encrypted[15..])
        .map_err(|err| FilenProvider::provider_error(err.to_string()))?;
    let plaintext = aes_gcm_decrypt(&key, iv, &data)?;
    String::from_utf8(plaintext).map_err(|err| FilenProvider::provider_error(err.to_string()))
}

fn encrypt_data(data: &[u8], key: &str) -> Result<Vec<u8>> {
    let key = key_string_to_bytes(key)?;
    let iv = random_string(12);
    let encrypted = aes_gcm_encrypt(&key, iv.as_bytes(), data)?;
    let mut output = Vec::with_capacity(12 + encrypted.len());
    output.extend_from_slice(iv.as_bytes());
    output.extend_from_slice(&encrypted);
    Ok(output)
}

fn decrypt_data(data: &[u8], key: &str) -> Result<Vec<u8>> {
    if data.len() < 28 {
        return Err(FilenProvider::provider_error(
            "encrypted Filen chunk too short".to_string(),
        ));
    }
    let key = key_string_to_bytes(key)?;
    let (iv, ciphertext) = data.split_at(12);
    aes_gcm_decrypt(&key, iv, ciphertext)
}

fn aes_gcm_encrypt(key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|err| FilenProvider::provider_error(err.to_string()))?;
    cipher
        .encrypt(Nonce::from_slice(nonce), plaintext)
        .map_err(|err| FilenProvider::provider_error(err.to_string()))
}

fn aes_gcm_decrypt(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|err| FilenProvider::provider_error(err.to_string()))?;
    cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|err| FilenProvider::provider_error(err.to_string()))
}

fn key_string_to_bytes(key: &str) -> Result<[u8; 32]> {
    let bytes = key.as_bytes();
    if bytes.len() != 32 {
        return Err(FilenProvider::provider_error(
            "Filen file key must be 32 bytes".to_string(),
        ));
    }
    let mut output = [0u8; 32];
    output.copy_from_slice(bytes);
    Ok(output)
}

fn hash_file_name(name: &str) -> String {
    let sha512 = Sha512::digest(name.to_lowercase().as_bytes());
    hex::encode(Sha1::digest(sha512))
}

fn sha512_hex(data: &[u8]) -> String {
    hex::encode(Sha512::digest(data))
}

fn random_string(len: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

fn pbkdf2_hmac_sha512(password: &[u8], salt: &[u8], iterations: u32, output_len: usize) -> Vec<u8> {
    let mut output = vec![0u8; output_len];
    let blocks = output_len.div_ceil(64);
    for block_index in 1..=blocks {
        let mut block_salt = Vec::with_capacity(salt.len() + 4);
        block_salt.extend_from_slice(salt);
        block_salt.extend_from_slice(&(block_index as u32).to_be_bytes());

        let mut u = hmac_sha512(password, &block_salt);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha512(password, &u);
            for (left, right) in t.iter_mut().zip(u.iter()) {
                *left ^= *right;
            }
        }

        let start = (block_index - 1) * 64;
        let end = (start + 64).min(output_len);
        output[start..end].copy_from_slice(&t[..end - start]);
    }
    output
}

fn hmac_sha512(key: &[u8], data: &[u8]) -> [u8; 64] {
    let mut normalized_key = [0u8; 128];
    if key.len() > 128 {
        normalized_key[..64].copy_from_slice(&Sha512::digest(key));
    } else {
        normalized_key[..key.len()].copy_from_slice(key);
    }

    let mut outer_key = [0x5cu8; 128];
    let mut inner_key = [0x36u8; 128];
    for index in 0..128 {
        outer_key[index] ^= normalized_key[index];
        inner_key[index] ^= normalized_key[index];
    }

    let mut inner = Sha512::new();
    inner.update(inner_key);
    inner.update(data);
    let inner_digest = inner.finalize();

    let mut outer = Sha512::new();
    outer.update(outer_key);
    outer.update(inner_digest);
    outer.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::{
        decrypt_data, decrypt_metadata, derive_login_material, encrypt_data, encrypt_metadata,
        hash_file_name, hmac_sha512, pbkdf2_hmac_sha512, FilenProvider, FilenSecrets,
    };

    #[test]
    fn from_secrets_requires_email_and_password() {
        let secrets = FilenSecrets {
            email: "user@example.com".to_string(),
            password: "secret".to_string(),
            two_factor_code: String::new(),
        };

        assert!(FilenProvider::from_secrets(secrets).is_ok());
        assert!(FilenProvider::from_secrets(FilenSecrets::default()).is_err());
    }

    #[test]
    fn hmac_sha512_matches_rfc_4231_test_case() {
        let mac = hmac_sha512(&[0x0b; 20], b"Hi There");

        assert_eq!(
            hex::encode(mac),
            "87aa7cdea5ef619d4ff0b4241a1d6cb0\
             2379f4e2ce4ec2787ad0b30545e17cde\
             daa833b7d6b8a702038b274eaea3f4e4\
             be9d914eeb61f1702e696c203a126854"
                .replace(' ', "")
        );
    }

    #[test]
    fn pbkdf2_hmac_sha512_matches_known_vector() {
        let derived = pbkdf2_hmac_sha512(b"password", b"salt", 1, 64);

        assert_eq!(
            hex::encode(derived),
            "867f70cf1ade02cff3752599a3a53dc4\
             af34c7a669815ae5d513554e1c8cf252\
             c02d470a285a0501bad999bfe943c08f\
             050235d7d68b1da55e63f73b60a57fce"
                .replace(' ', "")
        );
    }

    #[test]
    fn metadata_encryption_roundtrips() {
        let encrypted = encrypt_metadata("keplr", "master-key").unwrap();
        let decrypted = decrypt_metadata(&encrypted, "master-key").unwrap();

        assert_eq!(decrypted, "keplr");
    }

    #[test]
    fn data_encryption_roundtrips() {
        let key = "12345678901234567890123456789012";
        let encrypted = encrypt_data(b"fragment", key).unwrap();
        let decrypted = decrypt_data(&encrypted, key).unwrap();

        assert_eq!(decrypted, b"fragment");
    }

    #[test]
    fn file_name_hash_is_sha1_of_sha512() {
        assert_eq!(hash_file_name("keplr").len(), 40);
        assert_eq!(hash_file_name("keplr"), hash_file_name("keplr"));
        assert_eq!(hash_file_name("Keplr"), hash_file_name("keplr"));
    }

    #[test]
    fn login_derivation_is_stable() {
        let first = derive_login_material("password", "salt");
        let second = derive_login_material("password", "salt");

        assert_eq!(first.login_password, second.login_password);
        assert_eq!(first.master_key, second.master_key);
    }
}
