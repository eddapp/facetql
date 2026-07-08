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
