use std::collections::HashMap;
use crate::core::node::Node;
use crate::storage::binary;
use crate::storage::index::Index;
use crate::storage::wal;

pub struct StorageEngine {
    pub nodes: HashMap<String, Node>,
    pub index: Index,
}

impl StorageEngine {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            index: Index::new(),
        }
    }

    /// Rebuilds engine state by replaying enochian.data from disk.
    /// This is what makes storage actually durable across restarts —
    /// previously nothing ever read the file back, so a restart lost
    /// everything even though writes were being persisted.
    /// Because the log is append-only, replaying in file order and
    /// letting later records overwrite earlier ones for the same
    /// address reconstructs the correct final state.
    pub fn load() -> std::io::Result<Self> {
        let mut engine = Self::new();
        for (offset, node) in binary::read_all()? {
            engine.index.insert(node.address.clone(), offset);
            engine.nodes.insert(node.address.clone(), node);
        }
        Ok(engine)
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Write-ahead-log the intent, persist the node to disk, index its
    /// offset, then update the in-memory view. Order matters: WAL
    /// before the write is what makes recovery possible if the process
    /// dies mid-write.
    pub fn insert(&mut self, node: Node) -> Result<(), String> {
        wal::log(format!("INSERT {}", node.address));

        let offset = binary::append_node(&node).map_err(|e| e.to_string())?;
        self.index.insert(node.address.clone(), offset);
        self.nodes.insert(node.address.clone(), node);

        Ok(())
    }

    pub fn get(&self, address: &str) -> Option<&Node> {
        self.nodes.get(address)
    }
}
