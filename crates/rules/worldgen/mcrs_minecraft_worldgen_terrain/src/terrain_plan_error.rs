use mcrs_minecraft_biome::climate::EmptyParameterList;
use mcrs_minecraft_registries::Diagnostics;
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;
use mcrs_minecraft_worldgen_density_router::CompileError;
use mcrs_minecraft_worldgen_seed_map::BiomeTableError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TerrainPlanError {
    #[error("the dimension has no generator that fills columns")]
    NoColumnGenerator,
    #[error("the registries declare no noise settings registry")]
    NoNoiseSettingsRegistry,
    #[error("the dimension names noise settings the registry does not number: {settings:?}")]
    UnknownNoiseSettings {
        settings: Id<<NoiseGeneratorSettings as RegistryValue>::Registry>,
    },
    #[error("the noise settings did not compile: {0}")]
    RouterCompile(CompileError),
    #[error("the registries lack a name worldgen needs: {0}")]
    MissingNames(Diagnostics),
    #[error("{dimension}: mcrs:beta_cave carves only over a Beta biome source")]
    BetaCaveOutsideBetaSource { dimension: ResourceLocationBuf },
    #[error(
        "{dimension}: {settings} uses minecraft:beardifier other than as an operand of the add at the root of final_density"
    )]
    BeardifierMisplaced {
        dimension: ResourceLocationBuf,
        settings: ResourceLocationBuf,
    },
    #[error(
        "{dimension}: the final_density of {settings} is not add(_, minecraft:beardifier), so {structure} cannot adapt the terrain"
    )]
    BeardifierMissing {
        dimension: ResourceLocationBuf,
        settings: ResourceLocationBuf,
        structure: ResourceLocationBuf,
    },
    #[error(
        "{dimension}: {set} places at the spawn chunk with dimension_origin when the noise settings name a spawn_target, and there is no spawn finder yet"
    )]
    OriginNeedsSpawn {
        dimension: ResourceLocationBuf,
        set: ResourceLocationBuf,
    },
    #[error("a biome source lists no climate entry: {0}")]
    EmptyClimateList(#[from] EmptyParameterList),
    #[error("the biome source has no biome table: {0}")]
    BiomeTable(BiomeTableError),
}

impl TerrainPlanError {
    #[must_use]
    pub fn is_invalid_data_pack(&self) -> bool {
        match self {
            TerrainPlanError::BetaCaveOutsideBetaSource { .. }
            | TerrainPlanError::BeardifierMisplaced { .. }
            | TerrainPlanError::BeardifierMissing { .. }
            | TerrainPlanError::OriginNeedsSpawn { .. }
            | TerrainPlanError::EmptyClimateList(_) => true,
            TerrainPlanError::NoColumnGenerator
            | TerrainPlanError::NoNoiseSettingsRegistry
            | TerrainPlanError::UnknownNoiseSettings { .. }
            | TerrainPlanError::RouterCompile(_)
            | TerrainPlanError::MissingNames(_)
            | TerrainPlanError::BiomeTable(_) => false,
        }
    }
}
