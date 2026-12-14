use core::num::NonZeroUsize;

#[inline]
#[must_use]
pub fn floor_div(a: i32, b: i32) -> i32 {
    if b == 0 {
        return 0;
    }
    let quotient = a.wrapping_div(b);
    if a.wrapping_rem(b) != 0 && (a ^ b) < 0 {
        quotient.wrapping_sub(1)
    } else {
        quotient
    }
}

#[inline]
#[must_use]
pub fn floor_mod(a: i32, b: i32) -> i32 {
    a.wrapping_sub(floor_div(a, b).wrapping_mul(b))
}

#[inline]
#[must_use]
pub fn div_ceil_usize(value: usize, divisor: NonZeroUsize) -> usize {
    value / divisor + usize::from(value % divisor != 0)
}
