use mcrs_minecraft_registry_load::RegistryLoadError;
use mcrs_minecraft_resource_id::ResolveError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CorpusError {
    #[error("{0} is not a biome name")]
    BiomeName(String),
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    #[error("the server sends no {0}")]
    NotSent(&'static str),
    #[error("a biome tag names entry {0}, which is not a loaded biome")]
    TagMember(i32),
    #[error("the renumbered biomes do not load: {0}")]
    Load(#[from] RegistryLoadError),
}
