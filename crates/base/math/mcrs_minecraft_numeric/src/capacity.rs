const MIN_KEPT: usize = 64;

#[must_use]
pub fn kept_capacity(used: usize, capacity: usize) -> usize {
    if used < capacity / 4 {
        used.saturating_mul(2).max(MIN_KEPT)
    } else {
        capacity
    }
}
