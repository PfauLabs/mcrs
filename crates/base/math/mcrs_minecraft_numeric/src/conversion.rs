use core::num::{NonZeroU32, NonZeroU64, NonZeroUsize};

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
pub fn div_ceil_u64(value: u64, divisor: NonZeroU64) -> u64 {
    value / divisor + u64::from(value % divisor != 0)
}

#[inline]
#[must_use]
pub fn div_ceil_usize(value: usize, divisor: NonZeroUsize) -> usize {
    value / divisor + usize::from(value % divisor != 0)
}

#[inline]
#[must_use]
pub fn floor_div_by(value: i32, divisor: NonZeroU32) -> i32 {
    if value >= 0 {
        (value.cast_unsigned() / divisor).cast_signed()
    } else {
        !((!value).cast_unsigned() / divisor).cast_signed()
    }
}

#[inline]
#[must_use]
pub fn floor_mod_by(value: i32, divisor: NonZeroU32) -> u32 {
    if value >= 0 {
        value.cast_unsigned() % divisor
    } else {
        divisor.get() - 1 - (!value).cast_unsigned() % divisor
    }
}

#[inline]
#[must_use]
pub fn floor_div_by_i64(value: i64, divisor: NonZeroU64) -> i64 {
    if value >= 0 {
        (value.cast_unsigned() / divisor).cast_signed()
    } else {
        !((!value).cast_unsigned() / divisor).cast_signed()
    }
}

#[inline]
#[must_use]
pub fn floor_mod_by_i64(value: i64, divisor: NonZeroU64) -> u64 {
    if value >= 0 {
        value.cast_unsigned() % divisor
    } else {
        divisor.get() - 1 - (!value).cast_unsigned() % divisor
    }
}
