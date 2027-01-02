use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;

use mcrs_minecraft_protocol::{Decode, Encode};
use mcrs_minecraft_protocol_field::WireLookup;
use mcrs_minecraft_registries::{IdSet, Registries};
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use mcrs_minecraft_resource::{Registered, ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_resource_id::{Resolve, Resolver};
use mcrs_minecraft_wire::FromWire;
use mcrs_minecraft_wire::Sink;

pub use crate::common::hex;

pub trait WireCodec: FromWire<Wire: Encode> {
    fn encode_checked(&self, lookup: &WireLookup<'_>, out: &mut impl Sink) -> anyhow::Result<()> {
        Ok(self.to_wire(lookup)?.encode(out)?)
    }

    fn decode_checked(lookup: &WireLookup<'_>, r: &mut &[u8]) -> anyhow::Result<Self>
    where
        Self::Wire: for<'a> Decode<'a>,
    {
        let wire = Self::Wire::decode(r)?;
        Ok(Self::from_wire(wire, lookup)?)
    }
}

impl<T: FromWire<Wire: Encode>> WireCodec for T {}

pub fn wire_form<T: FromWire>(value: &T) -> T::Wire {
    value.to_wire(&block_lookup()).unwrap()
}

pub fn registries() -> &'static Registries {
    test_registries()
}

pub fn lookup() -> WireLookup<'static> {
    WireLookup::new(registries())
}

pub fn block_lookup() -> WireLookup<'static> {
    lookup().with_blocks(&test_corpus().0)
}

pub fn named<T: Resolve + fmt::Debug>(value: &T) -> T::Named {
    value
        .name(registries())
        .unwrap_or_else(|e| panic!("{value:?}: name: {e}"))
}

pub fn resolved<T: Resolve>(value: T::Named) -> Result<T, String> {
    T::resolve(value, registries()).map_err(|e| e.to_string())
}

fn key<R>(path: &str) -> ResourceKeyBuf<R> {
    ResourceKeyBuf::from_location(ResourceLocationBuf::minecraft(path).unwrap())
}

pub fn entry<R: Registered>(path: &str) -> Id<R> {
    registries().id(&key(path)).unwrap()
}

pub fn tag_set<R: Registered>(path: &str) -> IdSet<R> {
    let tag = mcrs_minecraft_resource::TagKeyBuf::from_location(
        ResourceLocationBuf::minecraft(path).unwrap(),
    );
    IdSet::Tag(registries().tag(&tag).unwrap())
}

pub fn one_set<R: Registered>(path: &str) -> IdSet<R> {
    list_set(&[path])
}

pub fn list_set<R: Registered>(paths: &[&str]) -> IdSet<R> {
    IdSet::List(paths.iter().map(|path| entry(path)).collect())
}

pub fn json_of<T: Resolve<Named: Serialize> + fmt::Debug>(value: &T) -> String {
    serde_json::to_string(&named(value)).unwrap()
}

pub fn read_json<T: Resolve<Named: DeserializeOwned>>(json: &str) -> Result<T, String> {
    resolved(serde_json::from_str::<T::Named>(json).map_err(|e| e.to_string())?)
}
