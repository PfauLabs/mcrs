use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_column::ReadyColumnError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FlatSettingsError {
    #[error("the heights of the flat layers add up to more than 4064")]
    HeightSum,
    #[error("a flat layer names {0}, which is not a block key")]
    Block(ResourceLocationBuf),
    #[error("the registries hold no biome registry")]
    NoBiomeRegistry,
    #[error(
        "the biome registry holds no minecraft:plains for a flat generator with no known biome"
    )]
    NoFallbackBiome,
    #[error("the flat biome has the id {0}, which does not fit a biome container")]
    BiomeId(u16),
    #[error(transparent)]
    Column(#[from] ReadyColumnError),
}
