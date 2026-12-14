use core::num::{NonZeroI32, NonZeroU32, NonZeroUsize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Divisor<N>(N);

impl Divisor<NonZeroU32> {
    pub const ONE: Self = Self(NonZeroU32::MIN);

    #[inline]
    #[must_use]
    pub const fn positive(value: i32) -> Option<Self> {
        if value <= 0 {
            return None;
        }
        match NonZeroU32::new(value.unsigned_abs()) {
            Some(divisor) => Some(Self(divisor)),
            None => None,
        }
    }

    #[inline]
    #[must_use]
    pub const fn get(self) -> i32 {
        self.0.get().cast_signed()
    }

    #[inline]
    #[must_use]
    pub fn floor_div(self, dividend: i32) -> i32 {
        if dividend >= 0 {
            (dividend.unsigned_abs() / self.0).cast_signed()
        } else {
            !((!dividend).unsigned_abs() / self.0).cast_signed()
        }
    }

    #[inline]
    #[must_use]
    pub fn floor_mod(self, dividend: i32) -> i32 {
        floor_remainder(dividend, self.0).cast_signed()
    }
}

impl Divisor<NonZeroI32> {
    #[inline]
    #[must_use]
    pub const fn signed(value: i32) -> Option<Self> {
        match NonZeroI32::new(value) {
            Some(divisor) => Some(Self(divisor)),
            None => None,
        }
    }

    #[inline]
    #[must_use]
    pub const fn get(self) -> i32 {
        self.0.get()
    }

    #[inline]
    #[must_use]
    pub fn checked_floor_div(self, dividend: i32) -> Option<i32> {
        let magnitude = self.0.unsigned_abs();
        if self.0.is_positive() {
            return Some(Divisor(magnitude).floor_div(dividend));
        }
        if dividend >= 0 {
            let quotient = dividend.unsigned_abs() / magnitude;
            let rounded = quotient + u32::from(dividend.unsigned_abs() % magnitude != 0);
            Some(-rounded.cast_signed())
        } else {
            i32::try_from(dividend.unsigned_abs() / magnitude).ok()
        }
    }

    #[inline]
    #[must_use]
    pub fn floor_mod(self, dividend: i32) -> i32 {
        let magnitude = self.0.unsigned_abs();
        let remainder = floor_remainder(dividend, magnitude);
        if self.0.is_positive() || remainder == 0 {
            remainder.cast_signed()
        } else {
            -(magnitude.get() - remainder).cast_signed()
        }
    }
}

impl Divisor<NonZeroUsize> {
    #[inline]
    #[must_use]
    pub const fn new(value: NonZeroUsize) -> Self {
        Self(value)
    }

    #[inline]
    #[must_use]
    pub const fn get(self) -> NonZeroUsize {
        self.0
    }

    #[inline]
    #[must_use]
    pub fn div_ceil(self, value: usize) -> usize {
        value / self.0 + usize::from(value % self.0 != 0)
    }
}

fn floor_remainder(dividend: i32, divisor: NonZeroU32) -> u32 {
    if dividend >= 0 {
        dividend.unsigned_abs() % divisor
    } else {
        divisor.get() - 1 - (!dividend).unsigned_abs() % divisor
    }
}
