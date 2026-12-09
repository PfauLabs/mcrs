use alloc::collections::BTreeMap;
use mcrs_minecraft_resource::ResourceKeyBuf;

use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use serde::{Deserialize, Serialize};

use crate::dimension::DimensionEntry;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldPreset<M: Refs = Resolved> {
    pub dimensions: BTreeMap<ResourceKeyBuf<Dimension>, DimensionEntry<M>>,
}

impl mcrs_minecraft_resource::RegistryValue for WorldPreset {
    type Registry = crate::registry_keys::WorldPreset;
}
