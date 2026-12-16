#[must_use]
pub const fn is_full_evaluation(tick_count: u64, phase: u8) -> bool {
    tick_count <= 1 || tick_count.wrapping_add(phase as u64).is_multiple_of(2)
}
