use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use crate::config;

/// Deletes in an append-only log can't remove bytes that are already
/// written — the v0.1 checkpoint had no delete route at all for this
/// reason (`can_write` existed but nothing called it). This adds the
/// standard append-only-storage answer: record the address as deleted
/// in its own log, and have `load()` filter tombstoned addresses out of
/// the rebuilt in-memory view. `enochian.data` itself is untouched, so
/// a deleted node's history is still recoverable by an operator who
/// needs to investigate — it's just no longer live.
pub fn append_tombstone(address: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(config::data_file("enochian.tombstones"))?;
    writeln!(file, "{address}")
}

/// Reads every tombstoned address. Order doesn't matter here — a
/// tombstone is permanent in v0.1 (no "un-delete"), so a set is enough.
pub fn read_tombstones() -> std::io::Result<HashSet<String>> {
    let file = match std::fs::File::open(config::data_file("enochian.tombstones")) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(e) => return Err(e),
    };
    Ok(BufReader::new(file)
        .lines()
        .filter_map(|l| l.ok())
        .filter(|l| !l.is_empty())
        .collect())
}
