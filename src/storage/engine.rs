use std::collections::HashMap;
use crate::core::node::Node;
use crate::core::edge::Edge;
use crate::storage::binary;
use crate::storage::index::Index;
use crate::storage::tombstone;
use crate::storage::wal;

pub struct StorageEngine {
    pub nodes: HashMap<String, Node>,
    pub index: Index,
    /// Adjacency lists, kept in both directions so "what does this node
    /// point to" and "what points to this node" are both O(1) lookups
    /// instead of a full scan — the thing a case-management graph needs
    /// most (e.g. "every step under this goal" and "every goal this
    /// step belongs to").
    pub edges_out: HashMap<String, Vec<Edge>>,
    pub edges_in: HashMap<String, Vec<Edge>>,
}

impl StorageEngine {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            index: Index::new(),
            edges_out: HashMap::new(),
            edges_in: HashMap::new(),
        }
    }

    /// Rebuilds engine state by replaying enochian.data and
    /// enochian.edges from disk, then applying enochian.tombstones so
    /// deleted addresses don't come back on restart. Because the logs
    /// are append-only, replaying in file order and letting later
    /// records win for the same key reconstructs the correct final
    /// state.
    pub fn load() -> std::io::Result<Self> {
        let mut engine = Self::new();

        for (offset, node) in binary::read_all()? {
            engine.index.insert(node.address.clone(), offset);
            engine.nodes.insert(node.address.clone(), node);
        }

        for (_offset, edge) in binary::read_all_records::<Edge>(binary::EDGES_PATH)? {
            engine.index_edge(edge);
        }

        for address in tombstone::read_tombstones()? {
            engine.nodes.remove(&address);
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
    ///
    /// This is also how "update" works: a node is keyed by address in
    /// the HashMap, so inserting again with the same address and a
    /// changed `data`/`visibility` overwrites the live value. The old
    /// record is still in enochian.data (append-only), just no longer
    /// the one `get()` returns — same pattern as the tombstone log.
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

    /// Tombstones a node so it no longer appears live, per the
    /// append-only delete model described on `tombstone::append_tombstone`.
    /// Callers are responsible for the `can_write` authorization check
    /// before calling this — the engine enforces storage invariants, not
    /// permissions (permissions live on `Node`/`Edge` and are checked at
    /// the API layer, same as the existing `can_read` calls).
    pub fn delete(&mut self, address: &str) -> Result<(), String> {
        wal::log(format!("DELETE {address}"));
        tombstone::append_tombstone(address).map_err(|e| e.to_string())?;
        self.nodes.remove(address);
        Ok(())
    }

    /// Creates a relationship between two existing nodes. Both
    /// endpoints must already exist — an edge to a nonexistent node is
    /// almost always a client bug (typo'd address, race with a delete)
    /// and silently allowing it would make graph traversals return
    /// dangling references with no signal of why.
    pub fn insert_edge(&mut self, edge: Edge) -> Result<(), String> {
        if !self.nodes.contains_key(&edge.from) {
            return Err(format!("edge 'from' address not found: {}", edge.from));
        }
        if !self.nodes.contains_key(&edge.to) {
            return Err(format!("edge 'to' address not found: {}", edge.to));
        }

        wal::log(format!("EDGE {} -{}-> {}", edge.from, edge.kind, edge.to));
        binary::append_record(binary::EDGES_PATH, &edge).map_err(|e| e.to_string())?;
        self.index_edge(edge);
        Ok(())
    }

    fn index_edge(&mut self, edge: Edge) {
        self.edges_out.entry(edge.from.clone()).or_default().push(edge.clone());
        self.edges_in.entry(edge.to.clone()).or_default().push(edge);
    }

    pub fn edges_from(&self, address: &str) -> &[Edge] {
        self.edges_out.get(address).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn edges_to(&self, address: &str) -> &[Edge] {
        self.edges_in.get(address).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Every live node owned by `owner`. Linear scan — fine at v0.1
    /// scale, and flagged here rather than hidden so it's an obvious
    /// spot to revisit (a secondary owner->addresses index) once a
    /// dataset makes this a real cost.
    pub fn nodes_by_owner(&self, owner: &str) -> Vec<&Node> {
        self.nodes.values().filter(|n| n.owner == owner).collect()
    }
}
