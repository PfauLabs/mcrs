use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use serde::{Deserialize, Serialize};

use crate::level::{SaveError, parse_saved_data, read_bytes, write_saved_data};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[serde(from = "bool", into = "bool")]
pub enum Autosave {
    #[default]
    On,
    Off,
}

impl From<bool> for Autosave {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
}

impl From<Autosave> for bool {
    fn from(autosave: Autosave) -> Self {
        autosave == Autosave::On
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartDimension {
    pub autosave: Autosave,
}

pub type StartDimensions = BTreeMap<ResourceKeyBuf<Dimension>, StartDimension>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StartData {
    dimensions: StartDimensions,
}

fn start_dimensions_path(world: &Path) -> PathBuf {
    world.join("data/mcrs/start_dimensions.dat")
}

pub fn read_start_dimensions(world: &Path) -> Result<StartDimensions, SaveError> {
    let path = start_dimensions_path(world);
    match read_bytes(&path) {
        Ok(bytes) => parse_saved_data(&bytes, &path).map(|StartData { dimensions }| dimensions),
        Err(SaveError::Missing { .. }) => Ok(StartDimensions::new()),
        Err(error) => Err(error),
    }
}

pub fn write_start_dimensions(world: &Path, dimensions: StartDimensions) -> Result<(), SaveError> {
    write_saved_data(&start_dimensions_path(world), StartData { dimensions })
}
