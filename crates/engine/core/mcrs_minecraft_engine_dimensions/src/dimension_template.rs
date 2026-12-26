use std::fmt;
use std::path::PathBuf;

use bevy_ecs::component::Component;
use mcrs_minecraft_data_value::DataValue;
use mcrs_minecraft_dimension_key::dimension_type_keys::OVERWORLD;
use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::Autosave;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_minecraft_worldgen_column::ColumnGenerator;

use crate::generator_types::GeneratorFailure;

#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub enum DimensionStorage {
    #[default]
    World,
    Folder(PathBuf),
    ReadOnly(PathBuf),
    Memory,
}

impl DimensionStorage {
    #[must_use]
    pub fn is_saved(&self) -> bool {
        match self {
            Self::World | Self::Folder(_) => true,
            Self::ReadOnly(_) | Self::Memory => false,
        }
    }
}

impl fmt::Display for DimensionStorage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::World => formatter.write_str("the save of the world"),
            Self::Folder(path) => write!(formatter, "the folder {}", path.display()),
            Self::ReadOnly(path) => write!(formatter, "the read-only folder {}", path.display()),
            Self::Memory => formatter.write_str("the memory"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenAtStart {
    Yes,
    #[default]
    No,
}

#[derive(Clone, Debug)]
pub struct DimensionTemplate {
    pub dimension_type: ResourceKeyBuf<DimensionType>,
    pub generator: Result<ChunkGenerator, GeneratorFailure>,
    pub seed: Option<WorldSeed>,
    pub structures: Option<StructureGeneration>,
    pub storage: DimensionStorage,
    pub autosave: Autosave,
    pub open_at_start: OpenAtStart,
}

impl DimensionTemplate {
    pub fn new<G: ColumnGenerator>(generator: G) -> Self {
        let generator = to_nbt_compound(&generator)
            .and_then(|fields| {
                ChunkGenerator::from_fields(G::TYPE, DataValue::from(NbtTag::Compound(fields)))
            })
            .map_err(|error| GeneratorFailure::new(G::TYPE, error));
        Self::with_generator(generator)
    }

    #[must_use]
    pub fn from_generator(generator: ChunkGenerator) -> Self {
        Self::with_generator(Ok(generator))
    }

    fn with_generator(generator: Result<ChunkGenerator, GeneratorFailure>) -> Self {
        Self {
            dimension_type: OVERWORLD.to_buf(),
            generator,
            seed: None,
            structures: None,
            storage: DimensionStorage::default(),
            autosave: Autosave::default(),
            open_at_start: OpenAtStart::default(),
        }
    }
}
