use crate::error::LibraryError;
use crate::span::Span;
use core::str::FromStr;

pub trait Number: Copy + PartialOrd + FromStr {
    const MIN: Self;
    const MAX: Self;
    const EXPECTED: LibraryError;

    fn invalid(token: Span) -> LibraryError;

    fn is_finite(self) -> bool;

    fn too_low(value: Self, min: Self) -> LibraryError;

    fn too_high(value: Self, max: Self) -> LibraryError;
}

impl Number for i32 {
    const MIN: Self = i32::MIN;
    const MAX: Self = i32::MAX;
    const EXPECTED: LibraryError = LibraryError::ExpectedInt;

    fn invalid(token: Span) -> LibraryError {
        LibraryError::InvalidInt(token)
    }

    fn is_finite(self) -> bool {
        true
    }

    fn too_low(value: Self, min: Self) -> LibraryError {
        LibraryError::IntegerTooLow { value, min }
    }

    fn too_high(value: Self, max: Self) -> LibraryError {
        LibraryError::IntegerTooHigh { value, max }
    }
}

impl Number for i64 {
    const MIN: Self = i64::MIN;
    const MAX: Self = i64::MAX;
    const EXPECTED: LibraryError = LibraryError::ExpectedLong;

    fn invalid(token: Span) -> LibraryError {
        LibraryError::InvalidLong(token)
    }

    fn is_finite(self) -> bool {
        true
    }

    fn too_low(value: Self, min: Self) -> LibraryError {
        LibraryError::LongTooLow { value, min }
    }

    fn too_high(value: Self, max: Self) -> LibraryError {
        LibraryError::LongTooHigh { value, max }
    }
}

impl Number for f32 {
    const MIN: Self = f32::MIN;
    const MAX: Self = f32::MAX;
    const EXPECTED: LibraryError = LibraryError::ExpectedFloat;

    fn invalid(token: Span) -> LibraryError {
        LibraryError::InvalidFloat(token)
    }

    fn is_finite(self) -> bool {
        f32::is_finite(self)
    }

    fn too_low(value: Self, min: Self) -> LibraryError {
        LibraryError::FloatTooLow { value, min }
    }

    fn too_high(value: Self, max: Self) -> LibraryError {
        LibraryError::FloatTooHigh { value, max }
    }
}

impl Number for f64 {
    const MIN: Self = f64::MIN;
    const MAX: Self = f64::MAX;
    const EXPECTED: LibraryError = LibraryError::ExpectedDouble;

    fn invalid(token: Span) -> LibraryError {
        LibraryError::InvalidDouble(token)
    }

    fn is_finite(self) -> bool {
        f64::is_finite(self)
    }

    fn too_low(value: Self, min: Self) -> LibraryError {
        LibraryError::DoubleTooLow { value, min }
    }

    fn too_high(value: Self, max: Self) -> LibraryError {
        LibraryError::DoubleTooHigh { value, max }
    }
}
