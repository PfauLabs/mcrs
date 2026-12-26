use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use serde::{Deserialize, Serialize};

use crate::level::{SaveError, parse_saved_data, read_bytes, write_saved_data};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Autosave {
    #[default]
    On,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartDimension {
    pub autosave: Autosave,
}

pub type StartDimensions = BTreeMap<ResourceKeyBuf<Dimension>, StartDimension>;

fn start_dimensions_path(world: &Path) -> PathBuf {
    world.join("data/mcrs/start_dimensions.dat")
}

pub fn read_start_dimensions(world: &Path) -> Result<StartDimensions, SaveError> {
    let path = start_dimensions_path(world);
    match read_bytes(&path) {
        Ok(bytes) => parse_saved_data(&bytes, &path),
        Err(SaveError::Missing { .. }) => Ok(StartDimensions::new()),
        Err(error) => Err(error),
    }
}

pub fn write_start_dimensions(world: &Path, start: &StartDimensions) -> Result<(), SaveError> {
    write_saved_data(&start_dimensions_path(world), start)
}
