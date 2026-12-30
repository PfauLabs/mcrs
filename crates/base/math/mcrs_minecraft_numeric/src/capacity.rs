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
    scratch.shrink_to(scratch_capacity(peak, scratch.capacity()));
}

#[must_use]
pub fn scratch_capacity(peak: usize, capacity: usize) -> usize {
    if peak < capacity / 4 {
        (capacity / 2).max(MIN_KEPT)
    } else {
        capacity
    }
}
