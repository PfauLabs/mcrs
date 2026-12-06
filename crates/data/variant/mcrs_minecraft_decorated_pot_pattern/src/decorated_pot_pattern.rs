use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecoratedPotPattern {
    pub asset_id: ResourceLocationBuf,
}

impl RegistryValue for DecoratedPotPattern {
    type Registry = mcrs_minecraft_decorated_pot_pattern_key::registry_keys::DecoratedPotPattern;
}

mcrs_minecraft_registries::resolve_as_is!(DecoratedPotPattern);
