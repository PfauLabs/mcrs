use alloc::boxed::Box;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};

use crate::UndecodedWireValue;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PatchKey<'name> {
    Unknown(ResourceLocation<'name>),
    Type(ComponentType),
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub enum PatchEntry {
    Value(UndecodedWireValue),
    Removal(ComponentType),
    Unknown(UndecodedValue),
}

impl PatchEntry {
    pub(crate) fn key(&self) -> PatchKey<'_> {
        match self {
            Self::Value(value) => PatchKey::Type(value.component()),
            Self::Removal(component) => PatchKey::Type(*component),
            Self::Unknown(value) => PatchKey::Unknown(value.name.as_location()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UndecodedValue {
    pub name: ResourceLocationBuf,
    pub bytes: Box<[u8]>,
}
