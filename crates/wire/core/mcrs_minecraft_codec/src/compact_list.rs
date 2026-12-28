use std::io::Write;

use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, read_held};
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::{Decode, Encode, FromWire, Result, WireNames};
use serde::de::SeqAccess;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, PartialEq)]
pub struct CompactList<T>(pub Vec<T>);

impl<T> Default for CompactList<T> {
    fn default() -> Self {
        CompactList(Vec::new())
    }
}

impl<T> AsRef<[T]> for CompactList<T> {
    fn as_ref(&self) -> &[T] {
        &self.0
    }
}

impl<T: Resolve> Resolve for CompactList<T> {
    type Named = CompactList<T::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        Vec::resolve(named.0, ctx).map(CompactList)
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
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
        read_held(d)
    }
}

impl<'de, T: Deserialize<'de>> ReadHeld<'de> for CompactList<T> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> std::result::Result<Self, A::Error> {
        if held.kind() == DataKind::List {
            held.read().map(CompactList)
        } else {
            held.read().map(|only| CompactList(vec![only]))
        }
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
