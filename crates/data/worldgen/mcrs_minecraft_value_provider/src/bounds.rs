use std::cmp::Ordering;

use mcrs_minecraft_codec::int_value;
use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, read_held};
use serde::de::{Error as _, SeqAccess};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MinMaxBounds<T> {
    pub min: Option<T>,
    pub max: Option<T>,
}

impl<T> MinMaxBounds<T> {
    pub const ANY: Self = MinMaxBounds {
        min: None,
        max: None,
    };

    pub fn is_any(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }

    pub fn matches(&self, value: T) -> bool
    where
        T: PartialOrd + Copy,
    {
        !self.min.is_some_and(|min| min > value) && !self.max.is_some_and(|max| max < value)
    }
}

pub trait Bound: Copy + Serialize {
    fn read<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error>;
    fn compare(self, other: Self) -> Ordering;
    fn java_string(self) -> String;
}

impl Bound for i32 {
    fn read<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        int_value(d)
    }

    fn compare(self, other: Self) -> Ordering {
        self.cmp(&other)
    }

    fn java_string(self) -> String {
        self.to_string()
    }
}

impl Bound for f64 {
    fn read<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        f64::deserialize(d)
    }

    fn compare(self, other: Self) -> Ordering {
        self.total_cmp(&other)
    }

    fn java_string(self) -> String {
        mcrs_minecraft_snbt::java_double(self)
    }
}

impl<T: Bound> Serialize for MinMaxBounds<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if let (Some(min), Some(max)) = (self.min, self.max)
            && min.compare(max) == Ordering::Equal
        {
            return min.serialize(s);
        }
        let mut map = s.serialize_map(None)?;
        if let Some(min) = &self.min {
            map.serialize_entry("min", min)?;
        }
        if let Some(max) = &self.max {
            map.serialize_entry("max", max)?;
        }
        map.end()
    }
}

fn optional_bound<'de, T: Bound, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::read(d).map(Some)
}

struct Exact<T>(T);

impl<'de, T: Bound> Deserialize<'de> for Exact<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::read(d).map(Exact)
    }
}

#[derive(Deserialize)]
#[serde(bound = "T: Bound")]
struct Range<T> {
    #[serde(default, deserialize_with = "optional_bound")]
    min: Option<T>,
    #[serde(default, deserialize_with = "optional_bound")]
    max: Option<T>,
}

impl<'de, T: Bound> Deserialize<'de> for MinMaxBounds<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        read_held(d)
    }
}

impl<'de, T: Bound> ReadHeld<'de> for MinMaxBounds<T> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        if held.kind() != DataKind::Map {
            let Exact(exact) = held.read()?;
            return Ok(MinMaxBounds {
                min: Some(exact),
                max: Some(exact),
            });
        }
        let Range::<T> { min, max } = held.read()?;
        if let (Some(lo), Some(hi)) = (min, max)
            && lo.compare(hi) == Ordering::Greater
        {
            return Err(A::Error::custom(format_args!(
                "Swapped bounds in range: Optional[{}] is higher than Optional[{}]",
                lo.java_string(),
                hi.java_string()
            )));
        }
        Ok(MinMaxBounds { min, max })
    }
}

#[cfg(test)]
mod tests {
    use super::MinMaxBounds;

    #[test]
    fn bounds_write_back_as_read() {
        for json in ["0.9", r#"{"min":0.9}"#, r#"{"min":0.1,"max":0.5}"#, "{}"] {
            let bounds: MinMaxBounds<f64> = serde_json::from_str(json).unwrap();
            assert_eq!(serde_json::to_string(&bounds).unwrap(), json);
        }
        assert!(serde_json::from_str::<MinMaxBounds<f64>>(r#"{"min":2,"max":1}"#).is_err());
    }

    #[test]
    fn reg_fld_006_bounds_ignore_an_unknown_field() {
        let bounds: MinMaxBounds<i32> = serde_json::from_str(r#"{"min":1,"zzz":2}"#).unwrap();
        assert_eq!(
            bounds,
            MinMaxBounds {
                min: Some(1),
                max: None
            }
        );
    }

    #[test]
    fn a_lower_bound_matches_at_and_above_it() {
        let at_least: MinMaxBounds<f64> = serde_json::from_str(r#"{"min":0.9}"#).unwrap();
        assert!(at_least.matches(1.0) && at_least.matches(0.9) && !at_least.matches(0.8));
    }
}
