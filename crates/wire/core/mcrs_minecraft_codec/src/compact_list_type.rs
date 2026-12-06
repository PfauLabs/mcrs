use std::fmt;
use std::io::Write;

use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::{Decode, Encode, FromWire, Result, WireNames};
use serde::de::{MapAccess, SeqAccess, Visitor, value};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Clone, Debug, PartialEq)]
pub struct CompactList<T>(pub Vec<T>);

impl<T> Default for CompactList<T> {
    fn default() -> Self {
        CompactList(Vec::new())
    }
}

impl<T> CompactList<T> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<T: Resolve> Resolve for CompactList<T> {
    type Named = CompactList<T::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        Vec::resolve(named.0, ctx).map(CompactList)
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        self.0.name(names).map(CompactList)
    }
}

impl<T: Serialize> Serialize for CompactList<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [only] => only.serialize(s),
            items => items.serialize(s),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for CompactList<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct ListVisitor<T>(std::marker::PhantomData<fn() -> T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ListVisitor<T> {
            type Value = CompactList<T>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a list or a single element")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                Vec::deserialize(value::SeqAccessDeserializer::new(seq)).map(CompactList)
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(value::MapAccessDeserializer::new(map)).map(|v| CompactList(vec![v]))
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                T::deserialize(value::StrDeserializer::new(v)).map(|v| CompactList(vec![v]))
            }

            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                T::deserialize(value::BoolDeserializer::new(v)).map(|v| CompactList(vec![v]))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                T::deserialize(value::I64Deserializer::new(v)).map(|v| CompactList(vec![v]))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                T::deserialize(value::U64Deserializer::new(v)).map(|v| CompactList(vec![v]))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                T::deserialize(value::F64Deserializer::new(v)).map(|v| CompactList(vec![v]))
            }
        }

        d.deserialize_any(ListVisitor(std::marker::PhantomData))
    }
}

impl<T: Encode> Encode for CompactList<T> {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.0.encode(w)
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for CompactList<T> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Vec::decode(r).map(CompactList)
    }
}

impl<T: FromWire> FromWire for CompactList<T> {
    type Wire = CompactList<T::Wire>;

    fn from_wire<C: WireNames>(
        wire: Self::Wire,
        ctx: &C,
    ) -> std::result::Result<Self, ResolveError> {
        Vec::from_wire(wire.0, ctx).map(CompactList)
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> std::result::Result<Self::Wire, ResolveError> {
        self.0.to_wire(ctx).map(CompactList)
    }
}
