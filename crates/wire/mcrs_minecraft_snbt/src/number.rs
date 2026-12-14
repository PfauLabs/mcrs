use alloc::vec::Vec;

use mcrs_minecraft_numeric::hex_value;

use crate::build::{ArrayKind, Scalar};
use crate::error::{IntegerType, SnbtErrorKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Radix {
    Binary,
    Decimal,
    Hex,
}

impl Radix {
    const fn base(self) -> u32 {
        match self {
            Self::Binary => 2,
            Self::Decimal => 10,
            Self::Hex => 16,
        }
    }

    fn digit(self, c: char) -> Option<u32> {
        let value = u32::from(hex_value(u8::try_from(c).ok()?)?);
        (value < self.base()).then_some(value)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signedness {
    Signed,
    Unsigned,
}

#[derive(Clone, Copy)]
pub(crate) struct Suffix {
    pub(crate) signedness: Option<Signedness>,
    pub(crate) ty: IntegerType,
}

#[derive(Clone, Copy)]
pub(crate) struct IntLiteral<'a> {
    pub(crate) negative: bool,
    pub(crate) radix: Radix,
    pub(crate) digits: &'a str,
    pub(crate) suffix: Option<Suffix>,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

pub(crate) struct FloatParts<'a> {
    pub(crate) whole: Option<&'a str>,
    pub(crate) fraction: Option<&'a str>,
    pub(crate) exponent: Option<Exponent<'a>>,
    pub(crate) float: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Exponent<'a> {
    pub(crate) negative: bool,
    pub(crate) digits: &'a str,
}

pub(crate) fn integer_value(
    literal: IntLiteral<'_>,
    ty: IntegerType,
) -> Result<i64, SnbtErrorKind> {
    let signed = literal
        .suffix
        .and_then(|suffix| suffix.signedness)
        .map_or(literal.radix == Radix::Decimal, |signedness| {
            signedness == Signedness::Signed
        });
    if !signed && literal.negative {
        return Err(SnbtErrorKind::ExpectedNonNegativeNumber);
    }
    let failure = SnbtErrorKind::NumberParseFailure {
        start: literal.start,
        end: literal.end,
        ty,
    };
    let mut magnitude: u128 = 0;
    for digit in literal
        .digits
        .chars()
        .filter_map(|c| literal.radix.digit(c))
    {
        magnitude = magnitude
            .checked_mul(u128::from(literal.radix.base()))
            .and_then(|m| m.checked_add(u128::from(digit)))
            .filter(|&m| m <= u128::from(u64::MAX))
            .ok_or(failure)?;
    }
    let bits = ty.bits();
    let limit: u128 = match (signed, literal.negative) {
        (true, true) => 1 << (bits - 1),
        (true, false) => (1 << (bits - 1)) - 1,
        (false, _) => (1 << bits) - 1,
    };
    if magnitude > limit {
        return Err(failure);
    }
    let raw = if literal.negative {
        (magnitude as i128).wrapping_neg() as i64
    } else {
        magnitude as u64 as i64
    };
    let shift = 64 - bits;
    Ok((raw << shift) >> shift)
}

pub(crate) fn array_element(
    literal: IntLiteral<'_>,
    kind: ArrayKind,
) -> Result<i64, SnbtErrorKind> {
    let ty = literal.suffix.map_or(kind.element(), |suffix| suffix.ty);
    let allowed = match kind {
        ArrayKind::Byte => matches!(ty, IntegerType::Byte),
        ArrayKind::Int => !matches!(ty, IntegerType::Long),
        ArrayKind::Long => true,
    };
    if !allowed {
        return Err(SnbtErrorKind::InvalidArrayElementType);
    }
    integer_value(literal, ty)
}

const FLOAT_TEXT: usize = 128;

pub(crate) fn float_value(negative: bool, parts: &FloatParts<'_>) -> Option<(Scalar, bool)> {
    let mut stack = [0u8; FLOAT_TEXT];
    let mut heap = Vec::new();
    let pieces = [
        if negative { "-" } else { "" },
        parts.whole.unwrap_or("0"),
        ".",
        parts.fraction.unwrap_or("0"),
        if parts.exponent.is_some() { "e" } else { "" },
        match parts.exponent {
            Some(Exponent { negative: true, .. }) => "-",
            _ => "",
        },
        parts.exponent.map_or("", |exponent| exponent.digits),
    ];
    let length: usize = pieces.iter().map(|piece| piece.len()).sum();
    let bytes = pieces
        .iter()
        .flat_map(|piece| piece.bytes())
        .filter(|&b| b != b'_');
    let text: &[u8] = if length <= FLOAT_TEXT {
        let mut used = 0;
        for (slot, byte) in stack.iter_mut().zip(bytes) {
            *slot = byte;
            used += 1;
        }
        stack.get(..used)?
    } else {
        heap.extend(bytes);
        &heap
    };
    let text = core::str::from_utf8(text).ok()?;
    Some(if parts.float {
        let value = text.parse::<f32>().ok().filter(|v| v.is_finite())? + 0.0;
        (Scalar::Float(value), value != 0.0)
    } else {
        let value = text.parse::<f64>().ok().filter(|v| v.is_finite())? + 0.0;
        (Scalar::Double(value), value != 0.0)
    })
}
