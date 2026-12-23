use core::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::java_integer::int_value;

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
    pub fn new(value: i32) -> Result<Self, OutOfRange> {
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotPositive(pub f32);

impl fmt::Display for NotPositive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Value must be positive: {}", self.0)
    }
}

impl core::error::Error for NotPositive {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "f32")]
pub struct PositiveFloat(pub f32);

impl TryFrom<f32> for PositiveFloat {
    type Error = NotPositive;

    fn try_from(value: f32) -> Result<Self, NotPositive> {
        if !(value > 0.0 && value <= f32::MAX) {
            return Err(NotPositive(value));
        }
        Ok(PositiveFloat(value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotNonNegative(pub f32);

impl fmt::Display for NotNonNegative {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Value must be non-negative: {}", self.0)
    }
}

impl core::error::Error for NotNonNegative {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "f32")]
pub struct NonNegativeFloat(pub f32);

impl TryFrom<f32> for NonNegativeFloat {
    type Error = NotNonNegative;

    fn try_from(value: f32) -> Result<Self, NotNonNegative> {
        if !(value.is_sign_positive() && value <= f32::MAX) {
            return Err(NotNonNegative(value));
        }
        Ok(NonNegativeFloat(value))
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_nbt::nbt_tag::NbtTag;

    use super::*;

    #[test]
    fn int_value_reads_any_number_as_java_does() {
        let read = |json: &str| serde_json::from_str::<NonNegativeInt>(json);
        assert_eq!(read("1.5").unwrap().0, 1);
        assert_eq!(read("2.9").unwrap().0, 2);
        assert_eq!(read("1e10").unwrap().0, 1410065408);
        assert_eq!(read("4294967297").unwrap().0, 1);
        assert_eq!(
            read("3000000000.0").unwrap_err().to_string(),
            "Value must be non-negative: -1294967296"
        );
        assert_eq!(read("1e300").unwrap().0, 0);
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
