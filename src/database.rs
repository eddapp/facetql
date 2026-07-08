use std::sync::{Arc, RwLock};
use crate::storage::engine::StorageEngine;

pub struct Database {
    pub engine: RwLock<StorageEngine>,
}

impl Database {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            engine: RwLock::new(StorageEngine::new()),
        })
    }
}
