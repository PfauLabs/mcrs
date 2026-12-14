use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::compile::FeatureCompileError;

use crate::structures::SetResolveError;
use crate::world_tables::WorldTablesError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PlanError {
    #[error(transparent)]
    Tables(#[from] WorldTablesError),
    #[error("the biome source names a biome or a parameter list that no registry holds")]
    UnknownBiomeSource,
    #[error("the biome {0} has no loaded definition")]
    UnloadedBiome(ResourceLocationBuf),
    #[error("the structure sets do not resolve: {0}")]
    StructureSets(SetResolveError),
    #[error("the feature steps do not resolve: {0}")]
    FeatureSteps(FeatureCompileError),
    #[error("the feature program does not resolve: {0}")]
    FeatureProgram(FeatureCompileError),
}
