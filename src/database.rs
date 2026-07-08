use std::sync::{Arc, RwLock};
use crate::storage::engine::StorageEngine;
use crate::core::generator;

pub struct Database {
    pub engine: RwLock<StorageEngine>,
}

impl Database {
    /// Loads existing state from enochian.data if it exists. On a
    /// genuinely fresh install (empty/missing data file), seeds the
    /// 12x13 genesis coordinate grid so there's something to query on
    /// first boot. Previously generate_genesis() was never called from
    /// anywhere — the grid existed in code but never actually ran.
    pub fn new() -> Arc<Self> {
        let mut engine = StorageEngine::load().unwrap_or_else(|e| {
            eprintln!("warning: failed to load enochian.data ({e}) — starting with empty storage");
            StorageEngine::new()
        });

        if engine.is_empty() {
            println!("No existing data found — seeding genesis coordinate grid (156 nodes)");
            for node in generator::generate_genesis() {
                if let Err(e) = engine.insert(node) {
                    eprintln!("warning: failed to seed genesis node: {e}");
                }
            }
        }

        Arc::new(Self {
            engine: RwLock::new(engine),
        })
    }
}
