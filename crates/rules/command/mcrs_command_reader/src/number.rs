use core::str::FromStr;
use mcrs_command_syntax::{LibraryError, Span};

pub trait Number: Copy + PartialOrd + FromStr {
    const MIN: Self;
    const MAX: Self;
    const EXPECTED: LibraryError;

    fn invalid(token: Span) -> LibraryError;

    fn too_low(value: Self, min: Self) -> LibraryError;

    fn too_high(value: Self, max: Self) -> LibraryError;
}

macro_rules! number {
    ($ty:ty, $expected:ident, $invalid:ident, $too_low:ident, $too_high:ident) => {
        impl Number for $ty {
            const MIN: Self = <$ty>::MIN;
            const MAX: Self = <$ty>::MAX;
            const EXPECTED: LibraryError = LibraryError::$expected;

            fn invalid(token: Span) -> LibraryError {
                LibraryError::$invalid(token)
            }

            fn too_low(value: Self, min: Self) -> LibraryError {
                LibraryError::$too_low { value, min }
            }

            fn too_high(value: Self, max: Self) -> LibraryError {
                LibraryError::$too_high { value, max }
            }
        }
    };
}

number!(i32, ExpectedInt, InvalidInt, IntegerTooLow, IntegerTooHigh);
number!(i64, ExpectedLong, InvalidLong, LongTooLow, LongTooHigh);
number!(f32, ExpectedFloat, InvalidFloat, FloatTooLow, FloatTooHigh);
number!(
    f64,
    ExpectedDouble,
    InvalidDouble,
    DoubleTooLow,
    DoubleTooHigh
);
