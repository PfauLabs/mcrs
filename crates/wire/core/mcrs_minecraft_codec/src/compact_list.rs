use std::fmt;
use std::io::Write;

use mcrs_minecraft_dispatch::{
    Buffered, BufferedDeserializer, MapFormDeserializer, SeqFormDeserializer,
};
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::{Decode, Encode, FromWire, Result, WireNames};
use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Clone, Debug, PartialEq)]
pub struct CompactList<T>(pub Vec<T>);

impl<T> Default for CompactList<T> {
    fn default() -> Self {
        CompactList(Vec::new())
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
        struct ListVisitor<T> {
            human_readable: bool,
            element: std::marker::PhantomData<fn() -> T>,
        }

        impl<'de, T: Deserialize<'de>> ListVisitor<T> {
            fn one<D: Deserializer<'de>>(deserializer: D) -> Result<CompactList<T>, D::Error> {
                T::deserialize(deserializer).map(|value| CompactList(vec![value]))
            }

            fn scalar<E: de::Error>(self, value: Buffered) -> Result<CompactList<T>, E> {
                Self::one(BufferedDeserializer::new(value, self.human_readable))
            }
        }

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ListVisitor<T> {
            type Value = CompactList<T>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a list or a single element")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                Vec::deserialize(SeqFormDeserializer::new(seq, self.human_readable))
                    .map(CompactList)
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                Self::one(MapFormDeserializer::new(map, self.human_readable))
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                self.scalar(Buffered::Str(v.to_owned()))
            }

            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                self.scalar(Buffered::Bool(v))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                self.scalar(Buffered::I64(v))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                self.scalar(Buffered::U64(v))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                self.scalar(Buffered::F64(v))
            }
        }

        let human_readable = d.is_human_readable();
        d.deserialize_any(ListVisitor {
            human_readable,
            element: std::marker::PhantomData,
        })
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
