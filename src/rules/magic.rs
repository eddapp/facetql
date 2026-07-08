pub fn validate_sum(values: &[u64], target: u64) -> bool {
    values.iter().sum::<u64>() == target
}
