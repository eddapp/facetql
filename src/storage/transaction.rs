use crate::core::node::Node;

pub enum Operation {
    Insert(Node),
    Update(Node),
    Delete(String),
}

pub struct Transaction {
    pub id: u64,
    pub operations: Vec<Operation>,
}

impl Transaction {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            operations: Vec::new(),
        }
    }
}
