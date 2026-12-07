//! Browser boundary only: policy and storage behavior stay in the shared engine.
use kplr_core::{Engine, Error, Policy, StoreHandle};
use kplr_transport::{ConnectionConfig, DriveBootstrap, DriveConfig, DriveStore};
use serde::Serialize;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

fn js_error(error: Error) -> JsValue {
    // Never echo config, provider bodies, or arbitrary Invalid payloads into JS.
    let (code, message) = match error {
        Error::NotFound => ("NotFound", "The catalog or requested object was not found."),
        Error::Conflict => ("Conflict", "The library changed. Refresh before trying again."),
        Error::Unauthorized => ("Unauthorized", "The provider rejected the credentials or permissions."),
        Error::Quota => ("Quota", "A provider has no available storage quota."),
        Error::RateLimited => ("RateLimited", "A provider is rate limiting requests. Try again later."),
        Error::Unavailable => ("Unavailable", "A provider could not be reached. Check connectivity and browser CORS configuration."),
        Error::Integrity => ("Integrity", "Integrity verification failed. Keep the original and check your key and providers."),
        Error::Invalid(_) => ("Invalid", "The configuration or operation is invalid. Check the key, policy, provider placement and file size."),
    };
    let error = js_sys::Error::new(message);
    error.set_name(code);
    error.into()
}

fn json<T: Serialize>(value: &T) -> Result<String, JsValue> {
    serde_json::to_string(value).map_err(|_| js_error(Error::Invalid("serialization".into())))
}

#[wasm_bindgen]
pub fn new_key() -> String {
    kplr_core::hex_key(&kplr_core::generate_key())
}

/// Reserves native identities; creates no folder or catalog. The caller must
/// preserve the returned plan together with its key before creating the library.
#[wasm_bindgen]
pub async fn plan_drive_library(access_token: String) -> Result<String, JsValue> {
    json(
        &DriveStore::plan_library(access_token)
            .await
            .map_err(js_error)?,
    )
}

#[wasm_bindgen]
pub async fn discover_drive_library(access_token: String, create: bool) -> Result<String, JsValue> {
    json(
        &DriveStore::discover_library(access_token, create)
            .await
            .map_err(js_error)?,
    )
}

#[wasm_bindgen]
pub struct Vault {
    engine: Engine,
    drive: Option<Rc<DriveStore>>,
}

#[wasm_bindgen]
impl Vault {
    #[wasm_bindgen(constructor)]
    pub fn new(config_json: &str) -> Result<Vault, JsValue> {
        let config: ConnectionConfig = serde_json::from_str(config_json)
            .map_err(|_| js_error(Error::Invalid("configuration".into())))?;
        Ok(Self {
            engine: config.engine().map_err(js_error)?,
            drive: None,
        })
    }

    /// One Drive library is one failure domain. Access token is intentionally
    /// separate from durable config and never exported as part of a recovery kit.
    pub fn from_drive(
        config_json: &str,
        key: &str,
        access_token: String,
    ) -> Result<Vault, JsValue> {
        let config: DriveConfig = serde_json::from_str(config_json)
            .map_err(|_| js_error(Error::Invalid("Drive configuration".into())))?;
        let drive = Rc::new(DriveStore::new(config, access_token).map_err(js_error)?);
        let engine = Engine::new(
            kplr_core::parse_key(key).map_err(js_error)?,
            vec![StoreHandle {
                id: "google-drive".into(),
                label: "Google Drive".into(),
                failure_domain: "google-drive-account".into(),
                store: drive.clone(),
            }],
            "google-drive".into(),
            None,
        )
        .map_err(js_error)?;
        Ok(Vault {
            engine,
            drive: Some(drive),
        })
    }

    pub async fn create_drive_folder(&self) -> Result<(), JsValue> {
        self.drive
            .as_ref()
            .ok_or_else(|| js_error(Error::Invalid("not a Drive session".into())))?
            .create_folder()
            .await
            .map_err(js_error)
    }

    /// Caller must obtain explicit consent for the disposable probe mutations.
    pub async fn qualify_drive(&self) -> Result<(), JsValue> {
        self.drive
            .as_ref()
            .ok_or_else(|| js_error(Error::Invalid("not a Drive session".into())))?
            .qualify()
            .await
            .map_err(js_error)
    }

    pub async fn confirm_drive_library(&self, bootstrap_json: &str) -> Result<(), JsValue> {
        let record: DriveBootstrap =
            serde_json::from_str(bootstrap_json).map_err(|_| js_error(Error::Integrity))?;
        self.drive
            .as_ref()
            .ok_or_else(|| js_error(Error::Invalid("not a Drive session".into())))?
            .confirm_library(&record)
            .await
            .map_err(js_error)
    }

    pub async fn mark_drive_initialized(&self, bootstrap_json: &str) -> Result<(), JsValue> {
        let record: DriveBootstrap =
            serde_json::from_str(bootstrap_json).map_err(|_| js_error(Error::Integrity))?;
        // Prove a readable catalog exists before marking this library initialized.
        self.engine.snapshot().await.map_err(js_error)?;
        self.drive
            .as_ref()
            .ok_or_else(|| js_error(Error::Invalid("not a Drive session".into())))?
            .mark_library_initialized(&record)
            .await
            .map_err(js_error)
    }

    pub fn drive_probe_pending(&self) -> bool {
        self.drive
            .as_ref()
            .is_some_and(|store| store.has_pending_probe())
    }

    pub async fn initialize(&self) -> Result<(), JsValue> {
        self.engine.initialize().await.map_err(js_error)
    }

    pub async fn snapshot(&self) -> Result<String, JsValue> {
        let catalog = self.engine.snapshot().await.map_err(js_error)?;
        let mut value = serde_json::to_value(&catalog)
            .map_err(|_| js_error(Error::Invalid("serialization".into())))?;
        // Keep chunk internals private to Core; expose its derived placement IDs.
        if let Some(files) = value.get_mut("files").and_then(|v| v.as_array_mut()) {
            for (value, file) in files.iter_mut().zip(&catalog.files) {
                value["provider_ids"] = serde_json::to_value(file.provider_ids())
                    .map_err(|_| js_error(Error::Invalid("serialization".into())))?;
            }
        }
        json(&value)
    }

    pub async fn upload(
        &self,
        name: String,
        bytes: Vec<u8>,
        policy_json: &str,
    ) -> Result<String, JsValue> {
        let policy: Policy = serde_json::from_str(policy_json)
            .map_err(|_| js_error(Error::Invalid("policy".into())))?;
        self.engine
            .upload(name, &bytes, policy)
            .await
            .map_err(js_error)
    }

    pub async fn download(&self, id: &str) -> Result<Vec<u8>, JsValue> {
        self.engine.download(id).await.map_err(js_error)
    }

    pub async fn verify(&self, id: &str) -> Result<String, JsValue> {
        json(&self.engine.verify(id).await.map_err(js_error)?)
    }

    pub async fn rename(&self, id: &str, name: String) -> Result<(), JsValue> {
        self.engine.rename(id, name).await.map_err(js_error)
    }

    pub async fn schedule_rotation(
        &self,
        id: &str,
        destination: &str,
        due_ms: f64,
        retire: bool,
    ) -> Result<String, JsValue> {
        if !due_ms.is_finite()
            || due_ms < 0.0
            || due_ms.fract() != 0.0
            || due_ms > 9_007_199_254_740_991.0
        {
            return Err(js_error(Error::Invalid("timestamp".into())));
        }
        self.engine
            .schedule_rotation(id, destination, due_ms as u64, retire)
            .await
            .map_err(js_error)
    }

    pub async fn run_jobs(&self) -> Result<usize, JsValue> {
        self.engine
            .run_jobs(kplr_core::now_ms())
            .await
            .map_err(js_error)
    }

    pub async fn retry_job(&self, id: &str) -> Result<(), JsValue> {
        self.engine.retry_job(id).await.map_err(js_error)
    }

    pub async fn checkpoint_catalog(&self) -> Result<(), JsValue> {
        self.engine.checkpoint_catalog().await.map_err(js_error)
    }
    pub async fn restore_checkpoint(&self) -> Result<(), JsValue> {
        self.engine.restore_checkpoint().await.map_err(js_error)
    }
    pub async fn backup_catalog(&self) -> Result<(), JsValue> {
        self.engine.backup_catalog().await.map_err(js_error)
    }

    pub async fn restore_catalog(&self) -> Result<(), JsValue> {
        self.engine.restore_catalog().await.map_err(js_error)
    }

    pub async fn record_diagnostic_report(&self) -> Result<String, JsValue> {
        json(
            &self
                .engine
                .record_diagnostic_report()
                .await
                .map_err(js_error)?,
        )
    }
    pub async fn diagnostics(&self) -> Result<String, JsValue> {
        json(&self.engine.diagnostics().await.map_err(js_error)?)
    }
}
