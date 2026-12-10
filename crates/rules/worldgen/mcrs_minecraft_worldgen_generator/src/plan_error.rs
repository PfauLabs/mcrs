use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::compile::FeatureCompileError;
use mcrs_minecraft_worldgen_terrain::TerrainPlanError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PlanError {
    #[error(transparent)]
    Terrain(#[from] TerrainPlanError),
    #[error("the biome {0} has no loaded definition")]
    UnloadedBiome(ResourceLocationBuf),
    #[error("the feature steps do not resolve: {0}")]
    FeatureSteps(FeatureCompileError),
    #[error("the feature program does not resolve: {0}")]
    FeatureProgram(FeatureCompileError),
}

impl PlanError {
    #[must_use]
    pub fn is_invalid_data_pack(&self) -> bool {
        match self {
            PlanError::Terrain(error) => error.is_invalid_data_pack(),
            PlanError::UnloadedBiome(_)
            | PlanError::FeatureSteps(_)
            | PlanError::FeatureProgram(_) => true,
        }
    }
}
