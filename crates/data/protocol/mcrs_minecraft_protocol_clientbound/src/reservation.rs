const MAX_RESERVED_BYTES: usize = 1 << 20;

pub(crate) fn reservation<T>(count: usize, fits_input: usize) -> usize {
    count
        .min(fits_input)
        .min(MAX_RESERVED_BYTES / size_of::<T>().max(1))
}
