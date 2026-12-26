use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_resource_id::Id;

use crate::chunk_generator::ChunkGenerator;
use crate::dimension::StructureGeneration;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct DimensionRecipe {
    pub dimension_type: Id<DimensionType>,
    pub generator: ChunkGenerator,
    pub seed: i64,
    pub structures: StructureGeneration,
}
