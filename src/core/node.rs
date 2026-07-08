use serde::{Serialize, Deserialize};
use super::coordinate::Coordinate;

/// Who is allowed to read a node.
/// Private: only the owner. Public: anyone who is authenticated at all.
/// This is intentionally minimal for v0.1 — a real ACL list per-node
/// (multiple grantees, per-relationship permissions) is the next step,
/// not yet built.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum Visibility {
    Private,
    Public,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Node {
    pub address: String,
    pub coordinate: Coordinate,
    pub value: u64,
    pub data: String,
    pub owner: String,
    pub visibility: Visibility,
}

impl Node {
    pub fn new(coordinate: Coordinate, address: String, owner: String) -> Self {
        Self {
            address,
            coordinate,
            value: 0,
            data: String::new(),
            owner,
            visibility: Visibility::Private,
        }
    }

    /// Address knowledge alone (e.g. "7Bm3") never grants access.
    /// Every read must pass through this check.
    pub fn can_read(&self, requester: &str) -> bool {
        self.visibility == Visibility::Public || self.owner == requester
    }

    /// Only the owner may mutate a node in this version.
    /// Shared/collaborative write access is a future ACL-list feature.
    /// Not yet called anywhere — there's no update/delete route in
    /// api/routes.rs yet for it to guard. Wire this in when those
    /// routes are built; don't skip it then.
    #[allow(dead_code)]
    pub fn can_write(&self, requester: &str) -> bool {
        self.owner == requester
    }
}
