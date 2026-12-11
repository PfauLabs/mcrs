use core::fmt;

use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use serde::de::{MapAccess, Visitor, value};
use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Default)]
pub(crate) struct NbtPredicate(pub(crate) NbtCompound);

impl PartialEq for NbtPredicate {
    fn eq(&self, other: &Self) -> bool {
        mcrs_minecraft_snbt::write_compound(&self.0)
            == mcrs_minecraft_snbt::write_compound(&other.0)
    }
}

impl<'de> Deserialize<'de> for NbtPredicate {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(CompoundVisitor).map(NbtPredicate)
    }
}

struct CompoundVisitor;

impl<'de> Visitor<'de> for CompoundVisitor {
    type Value = NbtCompound;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a compound or its SNBT text")
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<NbtCompound, E> {
        mcrs_minecraft_snbt::parse_compound(text).map_err(E::custom)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<NbtCompound, A::Error> {
        NbtCompound::deserialize(value::MapAccessDeserializer::new(map))
    }
}
