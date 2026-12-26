use std::path::{Path, PathBuf};

use mcrs_minecraft_registries::{Named, Refs, Registries, Resolve, Resolved, registry_value};
use mcrs_minecraft_world_preset::DimensionRecipe;
use serde::{Deserialize, Serialize};

use crate::level::{SaveError, parse_saved_data, read_bytes, write_saved_data};

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DimensionFile<M: Refs = Resolved> {
    pub recipe: DimensionRecipe<M>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
}

fn dimension_file_path(dimension: &Path) -> PathBuf {
    dimension.join("data/mcrs/dimension.dat")
}

pub fn read_dimension_file(
    dimension: &Path,
    registries: &Registries,
) -> Result<DimensionFile, SaveError> {
    let path = dimension_file_path(dimension);
    let file: DimensionFile<Named> = parse_saved_data(&read_bytes(&path)?, &path)?;
    DimensionFile::resolve(file, registries).map_err(|source| SaveError::Resolve { path, source })
}

pub fn write_dimension_file(
    dimension: &Path,
    file: &DimensionFile,
    registries: &Registries,
) -> Result<(), SaveError> {
    let path = dimension_file_path(dimension);
    match file.name(registries) {
        Ok(file) => write_saved_data(&path, file),
        Err(source) => Err(SaveError::Resolve { path, source }),
    }
}
