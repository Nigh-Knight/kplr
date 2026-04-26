pub mod dropbox;
pub mod google_drive;
pub mod onedrive;
pub mod trait_def;

use crate::error::{KeplrError, Result};

pub use trait_def::*;

pub async fn load_provider(name: &str) -> Result<Box<dyn CloudProvider>> {
    match name {
        "google_drive" => Ok(Box::new(google_drive::GoogleDriveProvider::new().await?)),
        "dropbox" => Ok(Box::new(dropbox::DropboxProvider::new().await?)),
        "onedrive" => Ok(Box::new(onedrive::OneDriveProvider::new().await?)),
        other => Err(KeplrError::Config(format!("unknown provider: {other}"))),
    }
}
