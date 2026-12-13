#[inline]
#[must_use]
pub fn bit_u128(index: u16) -> u128 {
    1u128.checked_shl(u32::from(index)).unwrap_or(0)
}
