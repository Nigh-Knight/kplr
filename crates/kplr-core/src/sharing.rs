//! Temporary sharing exports verified plaintext, never rewrites canonical storage.
//! An adapter must qualify its external recipient page separately from upload success.
use crate::{Engine, Error, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

#[derive(Clone, Serialize, Deserialize)]
pub struct ShareReceipt {
    pub provider: String,
    pub url: String,
    pub expires_at_ms: u64,
    pub preview_verified: bool,
}

#[async_trait(?Send)]
pub trait SharingProvider {
    /// Upload a temporary export using the provider's supported API. Never retain plaintext locally.
    async fn export(
        &self,
        name: &str,
        bytes: &[u8],
        expires_in_seconds: u32,
    ) -> Result<ShareReceipt>;
}

impl Engine {
    /// Consent must be requested at the interface: the recipient/provider may retain a copy.
    pub async fn share(
        &self,
        file_id: &str,
        provider: &dyn SharingProvider,
        expires_in_seconds: u32,
        consent_to_plaintext: bool,
    ) -> Result<ShareReceipt> {
        if !consent_to_plaintext {
            return Err(Error::Invalid("sharing requires explicit consent to send plaintext to the external provider; recipients can keep copies".into()));
        }
        if !(60..=7 * 24 * 3600).contains(&expires_in_seconds) {
            return Err(Error::Invalid(
                "choose a temporary export lifetime between one minute and seven days".into(),
            ));
        }
        let cat = self.snapshot().await?;
        let file = cat
            .files
            .iter()
            .find(|f| f.id == file_id)
            .ok_or(Error::NotFound)?;
        let bytes = Zeroizing::new(self.download(file_id).await?);
        provider
            .export(&file.name, &bytes, expires_in_seconds)
            .await
    }
}
