use async_trait::async_trait;
use tokio::sync::mpsc::UnboundedSender;

use crate::error::Result;

#[async_trait]
pub trait CloudProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn upload(
        &self,
        file_name: &str,
        data: &[u8],
        progress: Option<UnboundedSender<u64>>,
    ) -> Result<String>;
    async fn download(&self, file_id: &str) -> Result<Vec<u8>>;
    async fn delete(&self, file_id: &str) -> Result<()>;
    async fn quota(&self) -> Result<Quota>;
    async fn ping(&self) -> Result<bool>;
}

#[derive(Debug, Clone)]
pub struct Quota {
    pub used_bytes: u64,
    pub total_bytes: u64,
}
