use mcrs_minecraft_worldgen_column::ReadyColumnError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FlatSettingsError {
    #[error("the flat settings do not decode: {0}")]
    Shape(String),
    #[error("a flat layer has the height {0}, outside 0..=4064")]
    Height(i64),
    #[error("the heights of the flat layers add up to more than 4064")]
    HeightSum,
    #[error("a flat layer names {0}, which is not a block key")]
    Block(String),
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
