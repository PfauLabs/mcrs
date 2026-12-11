use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use serde::{Deserialize, Serialize};

use crate::PaintingVariantValue;
use crate::component::common::WireRef;
use mcrs_minecraft_wire::{Decode, Encode};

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
