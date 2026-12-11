use mcrs_minecraft_nbt_serde::nbt_int_array;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::java_integer::int_value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IntArray<const N: usize>(pub [i32; N]);

impl<const N: usize> Serialize for IntArray<N> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() {
            self.0[..].serialize(s)
        } else {
            nbt_int_array(&self.0[..], s)
        }
    }
}

impl<'de, const N: usize> Deserialize<'de> for IntArray<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Element(i32);

        impl<'de> Deserialize<'de> for Element {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                int_value(d).map(Element)
            }
        }

        let values = Vec::<Element>::deserialize(d)?;
        let len = values.len();
        values
            .into_iter()
            .map(|Element(v)| v)
            .collect::<Vec<i32>>()
            .try_into()
            .map(IntArray)
            .map_err(|_| D::Error::custom(format_args!("expected {N} ints, got {len}")))
    }
}
