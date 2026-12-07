//! Narrow Google Drive object storage. No name-based identity or unconditional
//! overwrite. Catalog writes stay disabled until this instance passes an explicit
//! disposable-object qualification. This is not authenticated provider certification.
use crate::{
    bounded_client, config::invalid, execute_bounded, validate_etag, WireResponse,
    MAX_OBJECT_BYTES, REQUEST_TIMEOUT,
};
use async_trait::async_trait;
use kplr_core::{Error, ObjectStore, PutCondition, Result, StoredObject};
use reqwest::{header::IF_MATCH, Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};

mod bootstrap;
pub use bootstrap::DriveBootstrap;

const API: &str = "https://www.googleapis.com";
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const OBJECT_MIME: &str = "application/octet-stream";
const META_FIELDS: &str =
    "id,etag,mimeType,parents(id),properties(key,value,visibility),labels(trashed)";

/// Durable connection identity, never an OAuth token. Browser sessions supply a
/// fresh token separately. Do not confuse another folder with an independent copy.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriveConfig {
    pub folder_id: String,
    pub catalog_id: String,
    pub recovery_id: Option<String>,
}
impl DriveConfig {
    fn validate(&self) -> Result<()> {
        if !valid_id(&self.folder_id)
            || !valid_id(&self.catalog_id)
            || self.folder_id == self.catalog_id
            || self
                .recovery_id
                .as_ref()
                .is_some_and(|id| !valid_id(id) || id == &self.folder_id || id == &self.catalog_id)
        {
            return Err(invalid("invalid Drive library identity"));
        }
        Ok(())
    }
}

// No Debug/Serialize: bearer token and pending internal object IDs stay private.
pub struct DriveStore {
    client: Client,
    config: DriveConfig,
    token: String,
    qualified: Cell<bool>,
    qualifying: Cell<bool>,
    pending_probe: RefCell<Option<String>>,
    #[cfg(test)]
    test_origin: Option<String>,
}

impl DriveStore {
    pub fn new(config: DriveConfig, access_token: String) -> Result<Self> {
        config.validate()?;
        if access_token.is_empty()
            || access_token.len() > 8192
            || !access_token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
        {
            return Err(invalid("invalid Google access token"));
        }
        Ok(Self {
            client: bounded_client()?,
            config,
            token: access_token,
            qualified: Cell::new(false),
            qualifying: Cell::new(false),
            pending_probe: RefCell::new(None),
            #[cfg(test)]
            test_origin: None,
        })
    }

    /// Reserves identities only (no file content or folder created). Persist this
    /// plan with the vault key BEFORE calling create_folder/initialize.
    pub async fn plan_library(access_token: String) -> Result<DriveConfig> {
        // Reservation has no folder dependency; sentinel identities are never sent.
        let temporary = DriveConfig {
            folder_id: "uncreated_folder".into(),
            catalog_id: "uncreated_catalog".into(),
            recovery_id: None,
        };
        let store = Self::new(temporary, access_token)?;
        store.plan().await
    }
    async fn plan(&self) -> Result<DriveConfig> {
        let folder_id = self.reserve_id().await?;
        let catalog_id = self.reserve_id().await?;
        let config = DriveConfig {
            folder_id,
            catalog_id,
            recovery_id: None,
        };
        config.validate()?;
        Ok(config)
    }

    /// Creates only the pre-reserved library folder, never an unrelated user's
    /// directory. Repeating after an ambiguous response validates the same ID.
    pub async fn create_folder(&self) -> Result<()> {
        let body = serde_json::to_vec(&json!({
            "id": self.config.folder_id, "title": "kplr library", "mimeType": FOLDER_MIME,
            "properties": [
                {"key":"kplr-format", "value":"1", "visibility":"PRIVATE"},
                {"key":"kplr-catalog", "value":self.config.catalog_id, "visibility":"PRIVATE"}
            ]
        }))
        .map_err(|_| Error::Integrity)?;
        let response = self
            .request(
                Method::POST,
                "/drive/v2/files",
                &[("fields", "id,etag")],
                Some("application/json"),
                body,
                None,
            )
            .await?;
        require_status(&response, &[200, 201, 409])?;
        self.validate_folder().await
    }

    pub fn is_qualified(&self) -> bool {
        self.qualified.get()
    }
    /// A cancelled/failed check may leave only its disposable probe; never silently
    /// claim cleanup. Repeating qualification first retries cleanup of that probe.
    pub fn has_pending_probe(&self) -> bool {
        self.pending_probe.borrow().is_some()
    }

    fn origin(&self) -> &str {
        #[cfg(test)]
        if let Some(origin) = &self.test_origin {
            return origin;
        }
        API
    }
    async fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        content_type: Option<&str>,
        bytes: Vec<u8>,
        etag: Option<&str>,
    ) -> Result<WireResponse> {
        if bytes.len() > MAX_OBJECT_BYTES {
            return Err(invalid("object exceeds transport size limit"));
        }
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.origin()))
            .query(query)
            .bearer_auth(&self.token)
            .timeout(REQUEST_TIMEOUT);
        if let Some(tag) = etag {
            validate_etag(tag)?;
            request = request.header(IF_MATCH, tag);
        }
        if let Some(content_type) = content_type {
            request = request.header("content-type", content_type).body(bytes);
        }
        let request = request
            .build()
            .map_err(|_| invalid("could not construct Drive request"))?;
        let response = execute_bounded(&self.client, request).await?;
        if response.status == StatusCode::UNAUTHORIZED {
            self.qualified.set(false);
        }
        Ok(response)
    }
    async fn metadata(&self, id: &str) -> Result<Metadata> {
        let response = self
            .request(
                Method::GET,
                &format!("/drive/v2/files/{id}"),
                &[("fields", META_FIELDS)],
                None,
                vec![],
                None,
            )
            .await?;
        require_status(&response, &[200])?;
        let metadata: Metadata =
            serde_json::from_slice(&response.bytes).map_err(|_| Error::Integrity)?;
        if metadata.id != id || metadata.labels.trashed {
            return Err(Error::Integrity);
        }
        validate_etag(&metadata.etag)?;
        Ok(metadata)
    }
    async fn validate_folder(&self) -> Result<()> {
        let m = self.metadata(&self.config.folder_id).await?;
        if m.mime_type != FOLDER_MIME
            || !m.property("kplr-format", "1")
            || !m.property("kplr-catalog", &self.config.catalog_id)
        {
            return Err(invalid("folder is not the selected kplr library"));
        }
        Ok(())
    }
    fn object<'a>(&'a self, key: &'a str) -> Result<(&'a str, &'static str)> {
        match key {
            "catalog.enc" => Ok((&self.config.catalog_id, "catalog")),
            "recovery/catalog.enc" => self
                .config
                .recovery_id
                .as_deref()
                .map(|id| (id, "recovery"))
                .ok_or_else(|| invalid("Drive recovery object not configured")),
            _ => {
                let id = key
                    .strip_prefix("objects/")
                    .filter(|id| valid_id(id))
                    .ok_or_else(|| invalid("invalid Drive object identity"))?;
                if id == self.config.folder_id
                    || id == self.config.catalog_id
                    || self.config.recovery_id.as_deref() == Some(id)
                {
                    return Err(invalid("reserved Drive identity used as a file object"));
                }
                Ok((id, "object"))
            }
        }
    }
    async fn owned(&self, id: &str, role: &str) -> Result<Metadata> {
        let m = self.metadata(id).await?;
        if m.mime_type != OBJECT_MIME
            || m.parents.len() != 1
            || m.parents[0].id != self.config.folder_id
            || !m.property("kplr-format", "1")
            || !m.property("kplr-vault", &self.config.folder_id)
            || !m.property("kplr-role", role)
        {
            return Err(invalid(
                "Drive object does not belong to this library operation",
            ));
        }
        Ok(m)
    }
    async fn read(&self, id: &str, role: &str) -> Result<StoredObject> {
        let before = self.owned(id, role).await?;
        let response = self
            .request(
                Method::GET,
                &format!("/drive/v2/files/{id}"),
                &[("alt", "media")],
                None,
                vec![],
                Some(&before.etag),
            )
            .await?;
        require_status(&response, &[200])?;
        let after = self.owned(id, role).await?;
        if before.etag != after.etag {
            return Err(Error::Conflict);
        }
        Ok(StoredObject {
            bytes: response.bytes,
            etag: after.etag,
        })
    }
    async fn reserve_id(&self) -> Result<String> {
        self.reserve_id_in("drive").await
    }
    async fn reserve_id_in(&self, space: &str) -> Result<String> {
        let response = self
            .request(
                Method::GET,
                "/drive/v2/files/generateIds",
                &[("maxResults", "1"), ("space", space)],
                None,
                vec![],
                None,
            )
            .await?;
        require_status(&response, &[200])?;
        #[derive(Deserialize)]
        struct Ids {
            ids: Vec<String>,
        }
        let mut value: Ids =
            serde_json::from_slice(&response.bytes).map_err(|_| Error::Integrity)?;
        if value.ids.len() != 1 {
            return Err(Error::Integrity);
        }
        let id = value.ids.pop().ok_or(Error::Integrity)?;
        if !valid_id(&id)
            || id == self.config.folder_id
            || id == self.config.catalog_id
            || self.config.recovery_id.as_deref() == Some(id.as_str())
        {
            return Err(Error::Integrity);
        }
        Ok(id)
    }
    async fn create_response(&self, id: &str, role: &str, bytes: &[u8]) -> Result<WireResponse> {
        let metadata = json!({"id": id, "title": "kplr object", "mimeType": OBJECT_MIME,
            "parents": [{"id": self.config.folder_id}], "properties": [
                {"key":"kplr-format","value":"1","visibility":"PRIVATE"},
                {"key":"kplr-vault","value":self.config.folder_id,"visibility":"PRIVATE"},
                {"key":"kplr-role","value":role,"visibility":"PRIVATE"}]});
        self.insert_multipart(metadata, bytes).await
    }
    async fn insert_multipart(&self, metadata: Value, bytes: &[u8]) -> Result<WireResponse> {
        // Binary content must never terminate its own MIME part.
        let mut boundary = format!("kplr_{}", kplr_core::hex_key(&kplr_core::generate_key()));
        while bytes
            .windows(boundary.len())
            .any(|part| part == boundary.as_bytes())
        {
            boundary = format!("kplr_{}", kplr_core::hex_key(&kplr_core::generate_key()));
        }
        let mut body = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes();
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        self.request(
            Method::POST,
            "/upload/drive/v2/files",
            &[("uploadType", "multipart"), ("fields", "id,etag")],
            Some(&format!("multipart/related; boundary={boundary}")),
            body,
            None,
        )
        .await
    }
    async fn update_response(&self, id: &str, bytes: Vec<u8>, etag: &str) -> Result<WireResponse> {
        self.request(
            Method::PUT,
            &format!("/upload/drive/v2/files/{id}"),
            &[("uploadType", "media"), ("fields", "id,etag")],
            Some(OBJECT_MIME),
            bytes,
            Some(etag),
        )
        .await
    }
    async fn remove(&self, id: &str, role: &str) -> Result<()> {
        let m = match self.owned(id, role).await {
            Ok(m) => m,
            Err(Error::NotFound) => return Ok(()),
            Err(e) => return Err(e),
        };
        let response = self
            .request(
                Method::DELETE,
                &format!("/drive/v2/files/{id}"),
                &[],
                None,
                vec![],
                Some(&m.etag),
            )
            .await?;
        require_status(&response, &[204, 404])
    }

    /// MUTATES a fresh disposable object. Call only after explicit user consent.
    /// Tests create-if-absent, current-tag update, stale-tag 412 rejection and exact
    /// readback; cleanup must also succeed. No persisted boolean can enable writes.
    pub async fn qualify(&self) -> Result<()> {
        if self.qualifying.replace(true) {
            return Err(invalid("Drive qualification is already running"));
        }
        struct Guard<'a>(&'a Cell<bool>);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _guard = Guard(&self.qualifying);
        self.qualified.set(false);
        let pending = self.pending_probe.borrow().clone();
        if let Some(id) = pending {
            self.remove(&id, "probe").await?;
            self.pending_probe.replace(None);
        }
        self.validate_folder().await?;
        let id = self.reserve_id().await?;
        self.pending_probe.replace(Some(id.clone()));
        let result = self.check_probe(&id).await;
        // Even if a provider accepts stale data, only this fresh probe was touched.
        let cleanup = self.remove(&id, "probe").await;
        if cleanup.is_ok() {
            self.pending_probe.replace(None);
        }
        cleanup?;
        result?;
        self.qualified.set(true);
        Ok(())
    }
    async fn check_probe(&self, id: &str) -> Result<()> {
        let first = kplr_core::generate_key().to_vec();
        let second = kplr_core::generate_key().to_vec();
        let created = self.create_response(id, "probe", &first).await?;
        let initial_tag = write_identity(&created, id)?;
        let read = self.read(id, "probe").await?;
        if read.bytes != first || read.etag != initial_tag {
            return Err(Error::Integrity);
        }
        let duplicate = self.create_response(id, "probe", &second).await?;
        if duplicate.status != StatusCode::CONFLICT {
            return Err(invalid("Drive create-if-absent qualification failed"));
        }
        let updated = self
            .update_response(id, second.clone(), &initial_tag)
            .await?;
        let next_tag = write_identity(&updated, id)?;
        if next_tag == initial_tag {
            return Err(invalid("Drive version evidence did not change"));
        }
        let stale = self.update_response(id, first, &initial_tag).await?;
        if stale.status != StatusCode::PRECONDITION_FAILED {
            return Err(invalid("Drive stale-write protection is not qualified"));
        }
        let read = self.read(id, "probe").await?;
        if read.bytes != second || read.etag != next_tag {
            return Err(Error::Integrity);
        }
        Ok(())
    }
    fn require_qualified(&self) -> Result<()> {
        if !self.qualified.get() {
            return Err(invalid(
                "explicit Drive write qualification required for this session",
            ));
        }
        Ok(())
    }
}

#[async_trait(?Send)]
impl ObjectStore for DriveStore {
    async fn allocate_key(&self, _suggested: &str) -> Result<String> {
        Ok(format!("objects/{}", self.reserve_id().await?))
    }
    async fn get(&self, key: &str) -> Result<StoredObject> {
        let (id, role) = self.object(key)?;
        self.read(id, role).await
    }
    async fn put(&self, key: &str, bytes: Vec<u8>, condition: PutCondition) -> Result<String> {
        self.require_qualified()?;
        if bytes.len() > MAX_OBJECT_BYTES - 4096 {
            return Err(invalid("Drive object exceeds size limit"));
        }
        let (id, role) = self.object(key)?;
        match condition {
            PutCondition::Any => Err(invalid("unconditional Drive writes are forbidden")),
            PutCondition::Absent => {
                self.validate_folder().await?;
                write_identity(&self.create_response(id, role, &bytes).await?, id)
            }
            PutCondition::Match(tag) => {
                if role == "object" {
                    return Err(invalid("published file objects are immutable"));
                }
                validate_etag(&tag)?;
                let m = self.owned(id, role).await?;
                if m.etag != tag {
                    return Err(Error::Conflict);
                }
                write_identity(&self.update_response(id, bytes, &tag).await?, id)
            }
        }
    }
    async fn delete(&self, key: &str) -> Result<()> {
        self.require_qualified()?;
        let (id, role) = self.object(key)?;
        if role != "object" {
            return Err(invalid("catalog deletion is not supported"));
        }
        self.remove(id, role).await
    }
}

fn valid_id(id: &str) -> bool {
    (8..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
#[derive(Deserialize)]
struct Metadata {
    id: String,
    etag: String,
    #[serde(rename = "mimeType")]
    mime_type: String,
    parents: Vec<Parent>,
    properties: Vec<Property>,
    labels: Labels,
}
#[derive(Deserialize)]
struct Parent {
    id: String,
}
#[derive(Deserialize)]
struct Labels {
    trashed: bool,
}
#[derive(Deserialize)]
struct Property {
    key: String,
    value: String,
    visibility: String,
}
impl Metadata {
    fn property(&self, key: &str, value: &str) -> bool {
        let mut matching = self.properties.iter().filter(|p| p.key == key);
        let valid = matching
            .next()
            .is_some_and(|p| p.value == value && p.visibility == "PRIVATE");
        valid && matching.next().is_none()
    }
}
fn require_status(response: &WireResponse, allowed: &[u16]) -> Result<()> {
    if allowed.contains(&response.status.as_u16()) {
        Ok(())
    } else {
        Err(drive_error(response.status, &response.bytes))
    }
}
fn write_identity(response: &WireResponse, id: &str) -> Result<String> {
    require_status(response, &[200, 201])?;
    #[derive(Deserialize)]
    struct Identity {
        id: String,
        etag: String,
    }
    let result: Identity = serde_json::from_slice(&response.bytes).map_err(|_| Error::Integrity)?;
    if result.id != id {
        return Err(Error::Integrity);
    }
    validate_etag(&result.etag)?;
    Ok(result.etag)
}
fn drive_error(status: StatusCode, body: &[u8]) -> Error {
    let parsed = serde_json::from_slice::<Value>(body).ok();
    let reason = parsed
        .as_ref()
        .and_then(|v| v.pointer("/error/errors/0/reason"))
        .and_then(Value::as_str);
    match status.as_u16() {
        401 => Error::Unauthorized,
        403 if matches!(reason, Some("storageQuotaExceeded")) => Error::Quota,
        403 if matches!(
            reason,
            Some("rateLimitExceeded" | "userRateLimitExceeded" | "dailyLimitExceeded")
        ) =>
        {
            Error::RateLimited
        }
        403 => Error::Unauthorized,
        404 => Error::NotFound,
        409 | 412 => Error::Conflict,
        429 => Error::RateLimited,
        408 | 500..=599 => Error::Unavailable,
        _ => invalid("Drive rejected the operation"),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "drive_tests.rs"]
mod tests;
