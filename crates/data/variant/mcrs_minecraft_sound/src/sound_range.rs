use core::fmt;
use std::io::Write;

use mcrs_minecraft_wire::{Decode, Encode, Result};
use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoundRange(pub Option<f32>);

impl Serialize for SoundRange {
    fn serialize<S: Serializer>(&self, s: S) -> core::result::Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for SoundRange {
    fn deserialize<D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        struct RangeVisitor;

        impl<'de> Visitor<'de> for RangeVisitor {
            type Value = SoundRange;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any value")
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> core::result::Result<SoundRange, E> {
                Ok(SoundRange(Some(v as f32)))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> core::result::Result<SoundRange, E> {
                Ok(SoundRange(Some(v as f32)))
            }

            fn visit_f64<E: serde::de::Error>(self, v: f64) -> core::result::Result<SoundRange, E> {
                Ok(SoundRange(Some(v as f32)))
            }

            fn visit_bool<E: serde::de::Error>(
                self,
                _: bool,
            ) -> core::result::Result<SoundRange, E> {
                Ok(SoundRange(None))
            }

            fn visit_str<E: serde::de::Error>(
                self,
                _: &str,
            ) -> core::result::Result<SoundRange, E> {
                Ok(SoundRange(None))
            }

            fn visit_bytes<E: serde::de::Error>(
                self,
                _: &[u8],
            ) -> core::result::Result<SoundRange, E> {
                Ok(SoundRange(None))
            }

            fn visit_unit<E: serde::de::Error>(self) -> core::result::Result<SoundRange, E> {
                Ok(SoundRange(None))
            }

            fn visit_none<E: serde::de::Error>(self) -> core::result::Result<SoundRange, E> {
                Ok(SoundRange(None))
            }

            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> core::result::Result<SoundRange, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(SoundRange(None))
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> core::result::Result<SoundRange, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(SoundRange(None))
            }
        }

        d.deserialize_any(RangeVisitor)
    }
}

impl Encode for SoundRange {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.0.encode(w)
    }
}

impl<'a> Decode<'a> for SoundRange {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Option::<f32>::decode(r).map(Self)
    }
}
