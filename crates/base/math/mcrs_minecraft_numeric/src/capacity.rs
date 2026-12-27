use alloc::vec::Vec;

const MIN_KEPT: usize = 64;

#[must_use]
pub fn kept_capacity(used: usize, capacity: usize) -> usize {
    if used < capacity / 4 {
        used.saturating_mul(2).max(MIN_KEPT)
    } else {
        capacity
    }
}

pub fn clear_scratch<T>(scratch: &mut Vec<T>) {
    clear_scratch_to_peak(scratch, scratch.len());
}

pub fn clear_scratch_to_peak<T>(scratch: &mut Vec<T>, peak: usize) {
    scratch.clear();
    let capacity = scratch.capacity();
    if peak < capacity / 4 {
        scratch.shrink_to((capacity / 2).max(peak.saturating_mul(2)).max(MIN_KEPT));
    }
}
