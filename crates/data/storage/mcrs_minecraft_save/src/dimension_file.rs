use std::path::{Path, PathBuf};

use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_registries::{Named, Refs, Registries, Resolved, registry_value};
use mcrs_minecraft_resource_id::Resolve;
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use serde::{Deserialize, Serialize};

use crate::level::{SaveError, parse_saved_data, read_bytes, write_saved_data};

#[derive(Debug, Clone, PartialEq)]
pub struct DimensionFile {
    pub recipe: DimensionRecipe,
    pub folder: Option<PathBuf>,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DimensionData<M: Refs = Resolved> {
    #[serde(rename = "type")]
    dimension_type: M::Id<DimensionType>,
    generator: ChunkGenerator<M>,
    seed: i64,
    generate_structures: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<PathBuf>,
}

impl From<DimensionData> for DimensionFile {
    fn from(data: DimensionData) -> Self {
        Self {
            recipe: DimensionRecipe {
                dimension_type: data.dimension_type,
                generator: data.generator,
                seed: data.seed,
                structures: StructureGeneration::from(data.generate_structures),
            },
            folder: data.folder,
        }
    }
}

impl From<&DimensionFile> for DimensionData {
    fn from(DimensionFile { recipe, folder }: &DimensionFile) -> Self {
        Self {
            dimension_type: recipe.dimension_type,
            generator: recipe.generator.clone(),
            seed: recipe.seed,
            generate_structures: recipe.structures == StructureGeneration::On,
            folder: folder.clone(),
        }
    }
}

pub(crate) fn dimension_file_path(dimension: &Path) -> PathBuf {
    dimension.join("data/mcrs/dimension.dat")
}

pub fn read_dimension_file(
    dimension: &Path,
    registries: &Registries,
) -> Result<DimensionFile, SaveError> {
    let path = dimension_file_path(dimension);
    let data: DimensionData<Named> = parse_saved_data(&read_bytes(&path)?, &path)?;
    DimensionData::resolve(data, registries)
        .map(DimensionFile::from)
        .map_err(|source| SaveError::Resolve { path, source })
}

pub fn write_dimension_file(
    dimension: &Path,
    file: &DimensionFile,
    registries: &Registries,
) -> Result<(), SaveError> {
    let path = dimension_file_path(dimension);
    match DimensionData::from(file).name(registries) {
        Ok(data) => write_saved_data(&path, data),
        Err(source) => Err(SaveError::Resolve { path, source }),
    }
}
