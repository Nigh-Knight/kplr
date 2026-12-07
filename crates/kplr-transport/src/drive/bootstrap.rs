//! Private Google appData bootstrap: unencrypted by explicit user choice, never
//! public/shared. Do not log or Debug this record: it contains the library key.
use super::*;
use std::collections::BTreeSet;

const NAME: &str = "kplr-bootstrap-v1.json";
const MAX_BOOTSTRAP: usize = 16 * 1024;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriveBootstrap {
    pub format: u32,
    pub id: String,
    pub key: String,
    pub drive: DriveConfig,
    #[serde(default)]
    pub initialized: bool,
}
impl DriveBootstrap {
    fn validate(&self) -> Result<()> {
        if self.format != 1 || !valid_id(&self.id) {
            return Err(Error::Integrity);
        }
        kplr_core::parse_key(&self.key).map_err(|_| Error::Integrity)?;
        self.drive.validate()?;
        if self.id == self.drive.folder_id
            || self.id == self.drive.catalog_id
            || self.drive.recovery_id.as_deref() == Some(&self.id)
        {
            return Err(Error::Integrity);
        }
        Ok(())
    }
}

impl DriveStore {
    /// Account-scoped discovery/creation. Requires drive.appdata + drive.file and
    /// explicit connect consent. Creates only appData metadata; never touches the
    /// catalog until the caller has rediscovered a unique confirmed bootstrap.
    pub async fn discover_library(
        access_token: String,
        create: bool,
    ) -> Result<Option<DriveBootstrap>> {
        let store = Self::new(
            DriveConfig {
                folder_id: "uncreated_folder".into(),
                catalog_id: "uncreated_catalog".into(),
                recovery_id: None,
            },
            access_token,
        )?;
        store.discover(create).await
    }
    pub(super) async fn discover(&self, create: bool) -> Result<Option<DriveBootstrap>> {
        let found = self.find_bootstrap().await?;
        if found.is_some() || !create {
            return Ok(found);
        }
        // A deleted bootstrap must not silently turn an existing encrypted library
        // into an empty library with a new key. Legacy folders need explicit import.
        let existing = self.request(Method::GET, "/drive/v2/files", &[
            ("spaces", "drive"), ("q", "trashed = false and mimeType = 'application/vnd.google-apps.folder' and properties has { key='kplr-format' and value='1' and visibility='PRIVATE' }"),
            ("maxResults", "1"), ("fields", "items(id),nextPageToken,incompleteSearch")
        ], None, vec![], None).await?;
        require_status(&existing, &[200])?;
        let existing: Value =
            serde_json::from_slice(&existing.bytes).map_err(|_| Error::Integrity)?;
        if existing["incompleteSearch"] == true
            || existing["nextPageToken"]
                .as_str()
                .is_some_and(|t| !t.is_empty())
            || existing["items"]
                .as_array()
                .is_some_and(|items| !items.is_empty())
        {
            return Err(invalid(
                "existing Drive library has no bootstrap; preserve it and use explicit recovery",
            ));
        }
        let mut drive = self.plan().await?;
        drive.recovery_id = Some(self.reserve_id().await?);
        let record = DriveBootstrap {
            format: 1,
            id: self.reserve_id_in("appDataFolder").await?,
            key: kplr_core::hex_key(&kplr_core::generate_key()),
            drive,
            initialized: false,
        };
        record.validate()?;
        // Query once more after ID allocation, before publishing a competing key.
        if let Some(existing) = self.find_bootstrap().await? {
            return Ok(Some(existing));
        }
        let metadata = json!({"id":record.id,"title":NAME,"mimeType":"application/json","parents":[{"id":"appDataFolder"}],
            "properties":[{"key":"kplr-format","value":"1","visibility":"PRIVATE"},{"key":"kplr-role","value":"bootstrap","visibility":"PRIVATE"}]});
        let bytes = serde_json::to_vec(&record).map_err(|_| Error::Integrity)?;
        let response = self.insert_multipart(metadata, &bytes).await?;
        write_identity(&response, &record.id)?;
        // Exact readback precedes any folder/catalog creation. Ambiguous writes
        // aren't retried under a new key; next discovery can find the same record.
        let read = self.read_bootstrap(&record.id).await?;
        if read.key != record.key
            || read.drive.folder_id != record.drive.folder_id
            || read.drive.catalog_id != record.drive.catalog_id
        {
            return Err(Error::Integrity);
        }
        let confirmed = self.find_bootstrap().await?.ok_or(Error::Conflict)?;
        if confirmed.id != record.id {
            return Err(Error::Conflict);
        }
        Ok(Some(confirmed))
    }
    /// Mark only after an authenticated catalog was read. Compare-and-swap the
    /// bootstrap too; never rewrite a competing key or erase recovery evidence.
    pub async fn mark_library_initialized(&self, record: &DriveBootstrap) -> Result<()> {
        self.require_qualified()?;
        self.confirm_library(record).await?;
        let before = self.bootstrap_metadata(&record.id).await?;
        let mut current = self.read_bootstrap(&record.id).await?;
        if current.key != record.key
            || current.drive.folder_id != self.config.folder_id
            || current.drive.catalog_id != self.config.catalog_id
        {
            return Err(Error::Conflict);
        }
        if current.initialized {
            return Ok(());
        }
        current.initialized = true;
        let bytes = serde_json::to_vec(&current).map_err(|_| Error::Integrity)?;
        let response = self
            .update_response(&record.id, bytes, &before.etag)
            .await?;
        write_identity(&response, &record.id)?;
        let after = self.read_bootstrap(&record.id).await?;
        if !after.initialized || after.key != record.key {
            return Err(Error::Integrity);
        }
        Ok(())
    }

    /// Refuse known concurrent bootstrap forks rather than selecting a winner.
    pub async fn confirm_library(&self, record: &DriveBootstrap) -> Result<()> {
        let current = self.find_bootstrap().await?.ok_or(Error::NotFound)?;
        if current.id != record.id
            || current.key != record.key
            || current.drive.folder_id != record.drive.folder_id
            || current.drive.catalog_id != record.drive.catalog_id
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    async fn find_bootstrap(&self) -> Result<Option<DriveBootstrap>> {
        let mut next = String::new();
        let mut pages = BTreeSet::new();
        let mut ids = BTreeSet::new();
        loop {
            if !pages.insert(next.clone()) || pages.len() > 100 {
                return Err(invalid("Drive discovery did not complete safely"));
            }
            let query = [
                ("spaces", "appDataFolder"),
                ("q", "trashed = false and title = 'kplr-bootstrap-v1.json'"),
                ("maxResults", "100"),
                ("fields", "items(id),nextPageToken,incompleteSearch"),
                ("pageToken", next.as_str()),
            ];
            let response = self
                .request(Method::GET, "/drive/v2/files", &query, None, vec![], None)
                .await?;
            require_status(&response, &[200])?;
            #[derive(Deserialize)]
            struct Item {
                id: String,
            }
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Page {
                #[serde(default)]
                items: Vec<Item>,
                next_page_token: Option<String>,
                #[serde(default)]
                incomplete_search: bool,
            }
            let page: Page =
                serde_json::from_slice(&response.bytes).map_err(|_| Error::Integrity)?;
            if page.incomplete_search {
                return Err(Error::Unavailable);
            }
            for item in page.items {
                if !valid_id(&item.id) {
                    return Err(Error::Integrity);
                }
                ids.insert(item.id);
                if ids.len() > 1 {
                    return Err(invalid("multiple Drive library bootstraps found; preserve all copies and resolve before continuing"));
                }
            }
            match page.next_page_token {
                Some(token) if !token.is_empty() && token.len() <= 4096 => next = token,
                Some(token) if !token.is_empty() => return Err(Error::Integrity),
                _ => break,
            }
        }
        match ids.into_iter().next() {
            Some(id) => Ok(Some(self.read_bootstrap(&id).await?)),
            None => Ok(None),
        }
    }
    async fn bootstrap_metadata(&self, id: &str) -> Result<Metadata> {
        let response=self.request(Method::GET,&format!("/drive/v2/files/{id}"),&[("fields","id,etag,title,mimeType,parents(id),properties(key,value,visibility),labels(trashed),spaces")],None,vec![],None).await?;
        require_status(&response, &[200])?;
        if response.bytes.len() > MAX_BOOTSTRAP {
            return Err(Error::Integrity);
        }
        let value: Value = serde_json::from_slice(&response.bytes).map_err(|_| Error::Integrity)?;
        if value["title"] != NAME
            || !value["spaces"]
                .as_array()
                .is_some_and(|spaces| spaces.len() == 1 && spaces[0] == "appDataFolder")
        {
            return Err(Error::Integrity);
        }
        let m: Metadata = serde_json::from_value(value).map_err(|_| Error::Integrity)?;
        if m.id != id
            || m.labels.trashed
            || m.mime_type != "application/json"
            || !m.property("kplr-format", "1")
            || !m.property("kplr-role", "bootstrap")
        {
            return Err(Error::Integrity);
        }
        validate_etag(&m.etag)?;
        Ok(m)
    }
    async fn read_bootstrap(&self, id: &str) -> Result<DriveBootstrap> {
        let before = self.bootstrap_metadata(id).await?;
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
        if response.bytes.len() > MAX_BOOTSTRAP {
            return Err(Error::Integrity);
        }
        let record: DriveBootstrap =
            serde_json::from_slice(&response.bytes).map_err(|_| Error::Integrity)?;
        record.validate()?;
        if record.id != id || self.bootstrap_metadata(id).await?.etag != before.etag {
            return Err(Error::Conflict);
        }
        Ok(record)
    }
}
