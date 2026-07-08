use std::collections::HashMap;

pub struct Index {
    pub addresses: HashMap<String, u64>,
}

impl Index {
    pub fn new() -> Self {
        Self {
            addresses: HashMap::new(),
        }
    }

    pub fn insert(&mut self, address: String, position: u64) {
        self.addresses.insert(address, position);
    }

    pub fn get(&self, address: &str) -> Option<u64> {
        self.addresses.get(address).copied()
    }
}
