use std::fs::OpenOptions;
use std::io::Write;
use crate::config;

/// Appends one operation to the write-ahead log before it's applied
/// to storage. Still plaintext / unencrypted in this checkpoint —
/// see SECURITY_NOTES.md for why that matters and what's next.
///
/// Writes to the configured data directory (see config.rs), not the
/// current working directory — matters once this is an installed
/// binary rather than something run from inside the repo.
pub fn log(operation: String) {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(config::data_file("enochian.wal"))
        .expect("failed to open WAL file");

    writeln!(file, "{}", operation).expect("failed to write WAL entry");
}
