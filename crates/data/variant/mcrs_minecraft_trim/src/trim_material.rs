use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::{FromWire, Refs, Resolved, registry_value};
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use mcrs_minecraft_wire::{Decode, Encode};
use serde::{Deserialize, Serialize};

#[registry_value]
#[derive(FromWire, Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct TrimMaterial<M: Refs = Resolved> {
    pub palette_id: ResourceLocationBuf,
    pub description: Text<M::Nbt>,
}

impl RegistryValue for TrimMaterial {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::TrimMaterial;
}
