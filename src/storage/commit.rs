use super::transaction::*;

pub fn commit(transaction: Transaction) {
    println!("Commit {}", transaction.id);
}
