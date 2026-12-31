use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::num::{NonZeroI64, NonZeroU32};

use serde::de::{Error, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::NonEmpty;
use crate::int_value::ranged_value;

pub trait StrictInts<'de>: Sized {
    fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Strict<T>(pub T);

impl<'de, T: StrictInts<'de>> Deserialize<'de> for Strict<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::read_strict(deserializer).map(Strict)
    }
}

pub fn strict<'de, D: Deserializer<'de>, T: StrictInts<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    T::read_strict(deserializer)
}

macro_rules! strict_integers {
    ($($target:ty),*) => {$(
        impl<'de> StrictInts<'de> for $target {
            fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let range = i64::from(<$target>::MIN)..=i64::from(<$target>::MAX);
                ranged_value(deserializer, range).map(|value| value as $target)
            }
        }
    )*};
}

strict_integers!(i8, u8, i16, u16, i32, u32, i64);

impl<'de> StrictInts<'de> for NonZeroU32 {
    fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        NonZeroU32::new(u32::read_strict(deserializer)?)
            .ok_or_else(|| Error::custom("Value must be positive: 0"))
    }
}

impl<'de> StrictInts<'de> for NonZeroI64 {
    fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        NonZeroI64::new(i64::read_strict(deserializer)?)
            .ok_or_else(|| Error::custom("Value must not be zero"))
    }
}

impl<'de, T: StrictInts<'de>> StrictInts<'de> for Option<T> {
    fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Option::<Strict<T>>::deserialize(deserializer)?.map(|value| value.0))
    }
}

impl<'de, T: StrictInts<'de>> StrictInts<'de> for Vec<T> {
    fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let values = Vec::<Strict<T>>::deserialize(deserializer)?;
        Ok(values.into_iter().map(|value| value.0).collect())
    }
}

impl<'de, T: StrictInts<'de>> StrictInts<'de> for NonEmpty<T> {
    fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let values = NonEmpty::<Strict<T>>::deserialize(deserializer)?;
        Ok(NonEmpty(
            values.0.into_iter().map(|value| value.0).collect(),
        ))
    }
}

impl<'de, K: Deserialize<'de> + Ord, T: StrictInts<'de>> StrictInts<'de> for BTreeMap<K, T> {
    fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries = BTreeMap::<K, Strict<T>>::deserialize(deserializer)?;
        Ok(entries
            .into_iter()
            .map(|(key, value)| (key, value.0))
            .collect())
    }
}

impl<'de, T: StrictInts<'de> + Copy + Default, const N: usize> StrictInts<'de> for [T; N] {
    fn read_strict<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Elements<T, const N: usize>(PhantomData<T>);

        impl<'de, T: StrictInts<'de> + Copy + Default, const N: usize> Visitor<'de> for Elements<T, N> {
            type Value = [T; N];

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(f, "a list of {N} integers")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<[T; N], A::Error> {
                let mut values = [T::default(); N];
                for (index, slot) in values.iter_mut().enumerate() {
                    *slot = seq
                        .next_element::<Strict<T>>()?
                        .ok_or_else(|| Error::invalid_length(index, &self))?
                        .0;
                }
                Ok(values)
            }
        }

        deserializer.deserialize_tuple(N, Elements(PhantomData))
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_nbt::nbt_tag::NbtTag;
    use mcrs_minecraft_nbt_serde::from_tag;

    use super::*;

    fn read<T: for<'de> StrictInts<'de>>(tag: &NbtTag) -> Option<T> {
        from_tag::<Strict<T>>(tag.clone()).ok().map(|value| value.0)
    }

    #[test]
    fn a_strict_integer_refuses_a_number_out_of_its_type() {
        let tags = [
            (
                NbtTag::Byte(-1),
                Some(-1),
                Some(255),
                Some(-1),
                None,
                Some(-1),
            ),
            (
                NbtTag::Int(200),
                None,
                Some(200),
                Some(200),
                Some(200),
                Some(200),
            ),
            (
                NbtTag::Int(40_000),
                None,
                None,
                None,
                Some(40_000),
                Some(40_000),
            ),
            (NbtTag::Long(1 << 32), None, None, None, None, Some(1 << 32)),
            (
                NbtTag::Double(5.7),
                Some(5),
                Some(5),
                Some(5),
                Some(5),
                Some(5),
            ),
            (NbtTag::Double(1.0e30), None, None, None, None, None),
        ];
        for (tag, byte, unsigned_byte, short, unsigned_int, long) in tags {
            assert_eq!(read::<i8>(&tag), byte, "{tag:?}");
            assert_eq!(read::<u8>(&tag), unsigned_byte, "{tag:?}");
            assert_eq!(read::<i16>(&tag), short, "{tag:?}");
            assert_eq!(read::<u32>(&tag), unsigned_int, "{tag:?}");
            assert_eq!(read::<i64>(&tag), long, "{tag:?}");
        }
        assert!(serde_json::from_str::<Strict<i8>>("300").is_err());
        assert!(serde_json::from_str::<Strict<u8>>("-1").is_err());
        assert!(serde_json::from_str::<Strict<i16>>("1.5").is_err());
    }
}
