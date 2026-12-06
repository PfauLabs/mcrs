use mcrs_minecraft_registries::{Ref, Refs, Resolved, registry_value};
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use serde::{Deserialize, Serialize};

use crate::Text;
use mcrs_minecraft_wire::{Decode, Encode};

pub type TrimMaterialRef<M> =
    Ref<M, mcrs_minecraft_item_component_key::registry_keys::TrimMaterial, TrimMaterial<M>>;

pub type TrimPatternRef<M> =
    Ref<M, mcrs_minecraft_item_component_key::registry_keys::TrimPattern, TrimPattern<M>>;

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
pub struct TrimMaterial<M: Refs = Resolved> {
    pub palette_id: ResourceLocationBuf,
    pub description: Text<M::Nbt>,
}

impl RegistryValue for TrimMaterial {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::TrimMaterial;
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(deny_unknown_fields)]
pub struct TrimPattern<M: Refs = Resolved> {
    pub asset_id: ResourceLocationBuf,
    pub description: Text<M::Nbt>,
    #[serde(default)]
    pub decal: bool,
}

impl RegistryValue for TrimPattern {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::TrimPattern;
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(deny_unknown_fields)]
pub struct Trim<M: Refs = Resolved> {
    pub material: TrimMaterialRef<M>,
    pub pattern: TrimPatternRef<M>,
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(transparent)]
pub struct ProvidesTrimMaterial<M: Refs = Resolved>(pub TrimMaterialRef<M>);
