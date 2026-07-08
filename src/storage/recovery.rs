use std::fs;

pub fn recover() {
    let log = fs::read_to_string("enochian.wal").unwrap_or_default();
    for action in log.lines() {
        println!("Recovering {}", action);
    }
}
