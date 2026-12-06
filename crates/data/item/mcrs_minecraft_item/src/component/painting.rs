use mcrs_minecraft_core::codec::Bounded;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use serde::{Deserialize, Serialize};

use crate::Text;
use crate::component::common::WireRef;
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use std::io::Write;

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaintingVariantValue<M: Refs = Resolved> {
    pub width: Bounded<1, 16, 1>,
    pub height: Bounded<1, 16, 1>,
    pub asset_id: ResourceLocationBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Text<M::Nbt>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<Text<M::Nbt>>,
}

impl RegistryValue for PaintingVariantValue {
    type Registry = mcrs_minecraft_item_component_key::registry_keys::PaintingVariantValue;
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
pub struct PaintingVariant<M: Refs = Resolved>(
    pub  WireRef<
        M,
        mcrs_minecraft_item_component_key::registry_keys::PaintingVariantValue,
        PaintingVariantValue<M>,
    >,
);

impl Encode for PaintingVariantValue<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        VarInt(self.width.0).encode(&mut w)?;
        VarInt(self.height.0).encode(&mut w)?;
        self.asset_id.encode(&mut w)?;
        self.title.encode(&mut w)?;
        self.author.encode(w)
    }
}

impl Decode<'_> for PaintingVariantValue<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(PaintingVariantValue {
            width: Bounded(VarInt::decode(r)?.0),
            height: Bounded(VarInt::decode(r)?.0),
            asset_id: ResourceLocationBuf::decode(r)?,
            title: Option::decode(r)?,
            author: Option::decode(r)?,
        })
    }
}
