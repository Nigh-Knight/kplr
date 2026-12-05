use crate::Result;
use async_trait::async_trait;
use std::rc::Rc;

pub struct StoredObject {
    pub bytes: Vec<u8>,
    pub etag: String,
}
#[derive(Clone, Debug)]
pub enum PutCondition {
    Any,
    Absent,
    Match(String),
}

#[async_trait(?Send)]
pub trait ObjectStore {
    async fn get(&self, key: &str) -> Result<StoredObject>;
    async fn put(&self, key: &str, bytes: Vec<u8>, condition: PutCondition) -> Result<String>;
    async fn delete(&self, key: &str) -> Result<()>;
}

#[derive(Clone)]
pub struct StoreHandle {
    pub id: String,
    pub label: String,
    pub failure_domain: String,
    pub store: Rc<dyn ObjectStore>,
}
