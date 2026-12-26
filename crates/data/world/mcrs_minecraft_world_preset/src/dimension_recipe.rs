use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use serde::{Deserialize, Serialize};

use crate::chunk_generator::ChunkGenerator;
use crate::dimension::StructureGeneration;

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DimensionRecipe<M: Refs = Resolved> {
    #[serde(rename = "type")]
    pub dimension_type: M::Id<DimensionType>,
    pub generator: ChunkGenerator<M>,
    pub seed: i64,
    pub structures: StructureGeneration,
}
