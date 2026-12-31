use alloc::vec::Vec;

const MAX_RESERVED_BYTES: usize = 1 << 20;

#[inline]
#[must_use]
pub fn reserved_vec<T>(count: usize) -> Vec<T> {
    Vec::with_capacity(count.min(MAX_RESERVED_BYTES / size_of::<T>().max(1)))
}
