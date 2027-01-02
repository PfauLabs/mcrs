use mcrs_minecraft_codec::is_default;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_item_shape_codec::BlockPredicateFile;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_key::registry_keys::Structure;
use serde::{Deserialize, Serialize};

use crate::fluid_predicate::FluidPredicate;
use crate::light_predicate::LightPredicate;

#[registry_value]
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct LocationPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "is_default")]
    pub(crate) position: PositionBounds,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) biomes: Option<M::Set<Biome>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) structures: Option<M::Set<Structure>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) dimension: Option<ResourceKeyBuf<Dimension>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) smokey: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) light: Option<LightPredicate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) block: Option<BlockPredicateFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) fluid: Option<FluidPredicate<M>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) can_see_sky: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
pub(crate) struct PositionBounds {
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub(crate) x: MinMaxBounds<f64>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub(crate) y: MinMaxBounds<f64>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub(crate) z: MinMaxBounds<f64>,
}
