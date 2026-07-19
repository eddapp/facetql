use std::fs;
use crate::config;

pub fn recover() {
    let log = fs::read_to_string(config::data_file("enochian.wal")).unwrap_or_default();
    for action in log.lines() {
        println!("Recovering {}", action);
    }
}
