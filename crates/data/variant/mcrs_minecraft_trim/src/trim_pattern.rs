use std::io::Write;

use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::{FromWire, Ref, Refs, Resolved, Wire, registry_value};
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use mcrs_minecraft_wire::{Decode, Encode, Result};
use serde::{Deserialize, Serialize};

pub type TrimPatternRef<M> =
    Ref<M, mcrs_minecraft_item_component_key::registry_keys::TrimPattern, TrimPattern<M>>;

#[registry_value]
#[derive(FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrimPattern<M: Refs = Resolved> {
    pub asset_id: ResourceLocationBuf,
    #[serde(default)]
    pub decal: bool,
    pub description: Text<M::Nbt>,
}

impl RegistryValue for TrimPattern {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::TrimPattern;
}

impl Encode for TrimPattern<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.asset_id.encode(&mut w)?;
        self.description.encode(&mut w)?;
        self.decal.encode(w)
    }
}

impl Decode<'_> for TrimPattern<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(TrimPattern {
            asset_id: ResourceLocationBuf::decode(r)?,
            description: Decode::decode(r)?,
            decal: bool::decode(r)?,
        })
    }
}
