use super::{coordinate::Coordinate, node::Node};

pub fn generate_genesis() -> Vec<Node> {
    let mut nodes = Vec::new();
    for y in 0..13u8 {
        for x in 0..12u8 {
            let coordinate = Coordinate::new(x, y, 0, 0);
            let address = format!("{}{}00", x, y);
            nodes.push(Node::new(coordinate, address, "system".to_string()));
        }
    }
    nodes
}
