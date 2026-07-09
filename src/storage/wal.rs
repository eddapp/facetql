use std::fs::OpenOptions;
use std::io::Write;

/// Appends one operation to the write-ahead log before it's applied
/// to storage. Still plaintext / unencrypted in this checkpoint —
/// see SECURITY_NOTES.md for why that matters and what's next.
pub fn log(operation: String) {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open("enochian.wal")
        .expect("failed to open WAL file");

    writeln!(file, "{}", operation).expect("failed to write WAL entry");
}
