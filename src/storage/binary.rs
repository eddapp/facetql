use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use crate::core::node::Node;

/// Appends a node to enochian.data as a length-prefixed record and
/// returns the byte offset it was written at.
///
/// Previous version used File::create(), which truncates the file on
/// every call — each new node silently destroyed every node written
/// before it. This was a data-loss bug, not just a missing feature.
pub fn append_node(node: &Node) -> std::io::Result<u64> {
    let bytes = bincode::serialize(node).expect("failed to serialize node");
    let len = bytes.len() as u32;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open("enochian.data")?;

    let offset = file.metadata()?.len();

    file.write_all(&len.to_le_bytes())?;
    file.write_all(&bytes)?;

    Ok(offset)
}

/// Reads a single node back from a known offset, using the length
/// prefix written by append_node to know how many bytes to read.
pub fn read_node_at(offset: u64) -> std::io::Result<Node> {
    let mut file = File::open("enochian.data")?;
    file.seek(SeekFrom::Start(offset))?;

    let mut len_buf = [0u8; 4];
    file.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;

    let mut data_buf = vec![0u8; len];
    file.read_exact(&mut data_buf)?;

    let node: Node = bincode::deserialize(&data_buf)
        .expect("failed to deserialize node — file may be corrupted");
    Ok(node)
}
