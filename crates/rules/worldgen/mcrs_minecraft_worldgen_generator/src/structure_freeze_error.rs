use mcrs_minecraft_registries::ResolveError;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::template::TemplateError;
use mcrs_minecraft_worldgen_structure::spawn_condition::VariantFreezeError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SetResolveError {
    #[error("names {keys}, which is not loaded")]
    KeysNotLoaded { keys: String },
    #[error("names {keys}, which is not loaded: {reason}")]
    KeysNotResolved { keys: String, reason: ResolveError },
    #[error("names the structure numbered {number}, which is not loaded")]
    StructureNumber { number: u16 },
    #[error("names the structure {name}, which is not loaded")]
    StructureNotLoaded { name: ResourceLocationBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StructureFreezeError {
    #[error("the {registry} registry holds more than 65536 entries")]
    TooManyEntries { registry: &'static str },
    #[error(transparent)]
    Resolve(#[from] SetResolveError),
    #[error("{owner}: {reason}")]
    Biomes {
        owner: ResourceLocationBuf,
        reason: SetResolveError,
    },
    #[error("{registry}: {reason}")]
    Variants {
        registry: ResourceLocationBuf,
        reason: VariantFreezeError<SetResolveError>,
    },
    #[error(transparent)]
    Template(#[from] TemplateError),
    #[error("{owner}: names the template pool {pool}, which is not loaded")]
    NamesPool {
        owner: ResourceLocationBuf,
        pool: ResourceLocationBuf,
    },
    #[error("{owner}: names the template {template}, which is not loaded")]
    NamesTemplate {
        owner: ResourceLocationBuf,
        template: ResourceLocationBuf,
    },
    #[error("{owner}: names the structure {structure}, which is not loaded")]
    NamesStructure {
        owner: ResourceLocationBuf,
        structure: ResourceLocationBuf,
    },
    #[error("{owner}: names the structure set {set}, which is not loaded")]
    NamesSet {
        owner: ResourceLocationBuf,
        set: ResourceLocationBuf,
    },
    #[error("{owner}: names the biome tag #{tag}, which is not loaded")]
    NamesBiomeTag {
        owner: ResourceLocationBuf,
        tag: String,
    },
    #[error("{pool}: a list element has no bounding box because every component is empty")]
    EmptyListElement { pool: ResourceLocationBuf },
    #[error(
        "{owner}: max_distance_from_center {distance} plus the terrain adaptation margin {margin} exceeds {max}"
    )]
    JigsawRange {
        owner: ResourceLocationBuf,
        distance: i32,
        margin: i32,
        max: i32,
    },
    #[error("{owner}: the pool alias {alias} is bound twice")]
    PoolAliasTwice {
        owner: ResourceLocationBuf,
        alias: ResourceLocationBuf,
    },
    #[error(
        "{owner}: the jigsaw at {position:?} in {template} names the template pool {pool}, which is neither loaded nor aliased"
    )]
    JigsawTarget {
        owner: ResourceLocationBuf,
        position: [i32; 3],
        template: String,
        pool: ResourceLocationBuf,
    },
    #[error("{owner}: spacing {spacing} is not larger than separation {separation}")]
    Spacing {
        owner: ResourceLocationBuf,
        spacing: i32,
        separation: i32,
    },
    #[error("{owner}: the exclusion zones cycle: {}", chain.join(" -> "))]
    ExclusionCycle {
        owner: ResourceLocationBuf,
        chain: Vec<String>,
    },
}
