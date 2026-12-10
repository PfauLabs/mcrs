use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_item::component::predicate::BlockPredicate;
use mcrs_minecraft_registries::{Named, Refs, Resolve, Resolved};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_key::registry_keys::Structure;
use serde::{Deserialize, Deserializer};

use crate::fluid_predicate::FluidPredicate;
use crate::light_predicate::LightPredicate;

#[derive(Clone, Debug, PartialEq, Resolve)]
pub struct LocationPredicate<M: Refs = Resolved> {
    pub(crate) position: PositionBounds,
    pub(crate) biomes: Option<M::Set<Biome>>,
    pub(crate) structures: Option<M::Set<Structure>>,
    pub(crate) dimension: Option<ResourceKeyBuf<Dimension>>,
    pub(crate) smokey: Option<bool>,
    pub(crate) light: Option<LightPredicate>,
    pub(crate) block: Option<BlockPredicate<M>>,
    pub(crate) fluid: Option<FluidPredicate<M>>,
    pub(crate) can_see_sky: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct PositionBounds {
    #[serde(default)]
    pub(crate) x: MinMaxBounds<f64>,
    #[serde(default)]
    pub(crate) y: MinMaxBounds<f64>,
    #[serde(default)]
    pub(crate) z: MinMaxBounds<f64>,
}

impl<'de> Deserialize<'de> for LocationPredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Repr {
            #[serde(default)]
            position: PositionBounds,
            #[serde(default)]
            biomes: Option<<Named as Refs>::Set<Biome>>,
            #[serde(default)]
            structures: Option<<Named as Refs>::Set<Structure>>,
            #[serde(default)]
            dimension: Option<ResourceKeyBuf<Dimension>>,
            #[serde(default)]
            smokey: Option<bool>,
            #[serde(default)]
            light: Option<LightPredicate>,
            #[serde(default)]
            block: Option<BlockPredicate<Named>>,
            #[serde(default)]
            fluid: Option<FluidPredicate<Named>>,
            #[serde(default)]
            can_see_sky: Option<bool>,
        }

        let repr = Repr::deserialize(d)?;
        Ok(LocationPredicate {
            position: repr.position,
            biomes: repr.biomes,
            structures: repr.structures,
            dimension: repr.dimension,
            smokey: repr.smokey,
            light: repr.light,
            block: repr.block,
            fluid: repr.fluid,
            can_see_sky: repr.can_see_sky,
        })
    }
}
