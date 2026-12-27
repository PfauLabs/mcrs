use core::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::int_value::{cut_int_value, int_value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bounded<const MIN: i32, const MAX: i32, const DEFAULT: i32 = 0>(pub i32);

impl<const MIN: i32, const MAX: i32, const DEFAULT: i32> From<i32> for Bounded<MIN, MAX, DEFAULT> {
    fn from(value: i32) -> Self {
        Bounded(value)
    }
}

impl<const MIN: i32, const MAX: i32, const DEFAULT: i32> From<Bounded<MIN, MAX, DEFAULT>> for i32 {
    fn from(value: Bounded<MIN, MAX, DEFAULT>) -> Self {
        value.0
    }
}

impl<const MIN: i32, const MAX: i32, const DEFAULT: i32> Default for Bounded<MIN, MAX, DEFAULT> {
    fn default() -> Self {
        Bounded(DEFAULT)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfRange {
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

impl fmt::Display for OutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { value, min, max } = *self;
        match (min, max) {
            (0, i32::MAX) => write!(f, "Value must be non-negative: {value}"),
            (1, i32::MAX) => write!(f, "Value must be positive: {value}"),
            _ => write!(f, "Value must be within range [{min};{max}]: {value}"),
        }
    }
}

impl core::error::Error for OutOfRange {}

impl<const MIN: i32, const MAX: i32, const DEFAULT: i32> Bounded<MIN, MAX, DEFAULT> {
    pub(crate) fn new(value: i32) -> Result<Self, OutOfRange> {
        if (MIN..=MAX).contains(&value) {
            Ok(Bounded(value))
        } else {
            Err(Self::out_of_range(value))
        }
    }

    fn out_of_range(value: i32) -> OutOfRange {
        OutOfRange {
            value,
            min: MIN,
            max: MAX,
        }
    }
}

pub fn cut_bounded<
    'de,
    D: Deserializer<'de>,
    const MIN: i32,
    const MAX: i32,
    const DEFAULT: i32,
>(
    deserializer: D,
) -> Result<Bounded<MIN, MAX, DEFAULT>, D::Error> {
    if deserializer.is_human_readable() {
        return Bounded::deserialize(deserializer);
    }
    Bounded::new(cut_int_value(deserializer)?).map_err(D::Error::custom)
}

impl<'de, const MIN: i32, const MAX: i32, const DEFAULT: i32> Deserialize<'de>
    for Bounded<MIN, MAX, DEFAULT>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = int_value(deserializer)?;
        if !(MIN..=MAX).contains(&value) {
            return Err(D::Error::custom(Self::out_of_range(value)));
        }
        Ok(Bounded(value))
    }
}

impl<const MIN: i32, const MAX: i32, const DEFAULT: i32> Serialize for Bounded<MIN, MAX, DEFAULT> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if !(MIN..=MAX).contains(&self.0) {
            return Err(serde::ser::Error::custom(Self::out_of_range(self.0)));
        }
        self.0.serialize(serializer)
    }
}

pub type NonNegativeInt = Bounded<0, { i32::MAX }>;
pub type Int = Bounded<{ i32::MIN }, { i32::MAX }>;
pub type PositiveInt = Bounded<1, { i32::MAX }>;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PositiveFloat(pub f32);

impl<'de> Deserialize<'de> for PositiveFloat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f32::deserialize(deserializer)?;
        if !(value > 0.0 && value <= f32::MAX) {
            return Err(D::Error::custom(format_args!(
                "Value must be positive: {value}"
            )));
        }
        Ok(PositiveFloat(value))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct NonNegativeFloat(pub f32);

impl<'de> Deserialize<'de> for NonNegativeFloat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f32::deserialize(deserializer)?;
        if !(value.is_sign_positive() && value <= f32::MAX) {
            return Err(D::Error::custom(format_args!(
                "Value must be non-negative: {value}"
            )));
        }
        Ok(NonNegativeFloat(value))
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_nbt::nbt_tag::NbtTag;

    use super::*;

    #[test]
    fn an_int_place_refuses_a_fraction_and_an_overflow() {
        let cases = [
            ("1", Some(1)),
            ("1.0", Some(1)),
            ("1e0", Some(1)),
            ("1.00000000000000001", Some(1)),
            ("-0", Some(0)),
            ("-0.0", Some(0)),
            ("3e2", Some(300)),
            ("1.5", None),
            ("-1.5", None),
            ("2147483648", None),
            ("4294967297", None),
            ("9007199254740993", None),
            ("1e30", None),
            ("1e400", None),
        ];
        for (json, expected) in cases {
            let read = serde_json::from_str::<Int>(json).ok();
            assert_eq!(read, expected.map(Bounded), "{json}");
        }
        assert!(serde_json::from_str::<Bounded<0, 3>>("3.9").is_err());
        let tags = [
            (NbtTag::Byte(1), Some(1)),
            (NbtTag::Short(1), Some(1)),
            (NbtTag::Long(1), Some(1)),
            (NbtTag::Float(1.0), Some(1)),
            (NbtTag::Double(5.7), Some(5)),
            (NbtTag::Double(-5.7), Some(-5)),
            (NbtTag::Double(-0.5), Some(0)),
            (NbtTag::Long(4_294_967_301), None),
            (NbtTag::Float(3.0e9), None),
            (NbtTag::Double(1.0e30), None),
            (NbtTag::String("1".into()), None),
        ];
        for (tag, expected) in tags {
            let read = mcrs_minecraft_nbt_serde::from_tag::<Int>(tag.clone()).ok();
            assert_eq!(read, expected.map(Bounded), "{tag:?}");
        }
        let ranged = mcrs_minecraft_nbt_serde::from_tag::<Bounded<0, 3>>(NbtTag::Double(3.9));
        assert_eq!(ranged.ok(), Some(Bounded(3)));
    }

    #[test]
    fn a_positive_float_is_a_float_up_to_the_largest_finite_one() {
        let read = |json: &str| serde_json::from_str::<PositiveFloat>(json).map(|value| value.0);
        assert_eq!(read("0.5").unwrap(), 0.5);
        assert_eq!(read("3.4028235e38").unwrap(), f32::MAX);
        for out_of_range in ["0", "-0.0", "-1", "1e39"] {
            assert!(read(out_of_range).is_err(), "{out_of_range}");
        }
        assert_eq!(
            mcrs_minecraft_nbt_serde::to_nbt_tag(&PositiveFloat(0.5)).unwrap(),
            NbtTag::Float(0.5)
        );
    }
}
