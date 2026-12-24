use mcrs_minecraft_nbt_serde::nbt_int_array;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::int_value::{cut_int_value, int_value};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CutIntArray<const N: usize>(pub [i32; N]);

struct Exact(i32);

impl<'de> Deserialize<'de> for Exact {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        int_value(d).map(Exact)
    }
}

struct Cut(i32);

impl<'de> Deserialize<'de> for Cut {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        cut_int_value(d).map(Cut)
    }
}

fn ints<'de, D, T, const N: usize>(d: D, value: fn(T) -> i32) -> Result<[i32; N], D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let values = Vec::<T>::deserialize(d)?;
    let len = values.len();
    values
        .into_iter()
        .map(value)
        .collect::<Vec<i32>>()
        .try_into()
        .map_err(|_| D::Error::custom(format_args!("expected {N} ints, got {len}")))
}

impl<'de, const N: usize> Deserialize<'de> for IntArray<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        ints(d, |Exact(v)| v).map(IntArray)
    }
}

impl<'de, const N: usize> Deserialize<'de> for CutIntArray<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        ints(d, |Cut(v)| v).map(CutIntArray)
    }
}
