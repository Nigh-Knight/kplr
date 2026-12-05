//! Browser boundary only: policy and storage behavior stay in the shared engine.
use kplr_core::{Engine, Error, Policy};
use kplr_transport::ConnectionConfig;
use serde::Serialize;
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

#[wasm_bindgen]
pub struct Vault {
    engine: Engine,
}

#[wasm_bindgen]
impl Vault {
    #[wasm_bindgen(constructor)]
    pub fn new(config_json: &str) -> Result<Vault, JsValue> {
        let config: ConnectionConfig = serde_json::from_str(config_json)
            .map_err(|_| js_error(Error::Invalid("configuration".into())))?;
        Ok(Self {
            engine: config.engine().map_err(js_error)?,
        })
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

    pub async fn backup_catalog(&self) -> Result<(), JsValue> {
        self.engine.backup_catalog().await.map_err(js_error)
    }

    pub async fn restore_catalog(&self) -> Result<(), JsValue> {
        self.engine.restore_catalog().await.map_err(js_error)
    }

    pub async fn diagnostics(&self) -> Result<String, JsValue> {
        json(&self.engine.diagnostics().await.map_err(js_error)?)
    }
}
