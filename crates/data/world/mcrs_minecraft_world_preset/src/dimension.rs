use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::fmt;

use serde::{Deserialize, Serialize};

use crate::chunk_generator::ChunkGenerator;
use mcrs_minecraft_dimension::Dimension;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_registries::{Refs, Registries, Resolved, registry_value};
use mcrs_minecraft_resource::{ResourceKey, ResourceKeyBuf};

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DimensionEntry<M: Refs = Resolved> {
    #[serde(rename = "type")]
    pub dimension_type: M::Id<DimensionType>,
    pub generator: ChunkGenerator<M>,
}

impl mcrs_minecraft_resource::RegistryValue for DimensionEntry {
    type Registry = DimensionKey;
}

impl DimensionEntry {
    pub fn split(&self) -> (Dimension, ChunkGenerator) {
        let dimension = Dimension {
            dimension_type: self.dimension_type,
        };
        (dimension, self.generator.clone())
    }

    pub fn join((dimension, generator): (&Dimension, &ChunkGenerator)) -> Self {
        DimensionEntry {
            dimension_type: dimension.dimension_type,
            generator: generator.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StructureGeneration {
    #[default]
    On,
    Off,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DimensionGeneration {
    pub generator: ChunkGenerator,
    pub structures: StructureGeneration,
}

pub type Dimensions = BTreeMap<ResourceKeyBuf<DimensionKey>, DimensionEntry>;

const LEADING: [ResourceKey<'static, DimensionKey>; 3] = [
    mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD,
    mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER,
    mcrs_minecraft_dimension_key::dimension_keys::THE_END,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimensionBakeError {
    RegistryNotLoaded,
    NoOverworld,
    Empty,
}

impl fmt::Display for DimensionBakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let registry = mcrs_minecraft_dimension_key::registry_keys::DIMENSION;
        match self {
            DimensionBakeError::RegistryNotLoaded => write!(f, "{registry} is not loaded"),
            DimensionBakeError::NoOverworld => write!(
                f,
                "{registry}: the dimension list has no {}, which every world needs",
                mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD
            ),
            DimensionBakeError::Empty => write!(
                f,
                "{registry}: the dimension list is empty, so no player has a dimension to spawn in"
            ),
        }
    }
}

impl core::error::Error for DimensionBakeError {}

pub fn bake(
    base: &Dimensions,
    registries: &Registries,
) -> Result<Vec<(ResourceKeyBuf<DimensionKey>, DimensionEntry)>, DimensionBakeError> {
    let baked = merge(base, registries)?;
    if !baked
        .first()
        .is_some_and(|(key, _)| *key == mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD)
    {
        return Err(DimensionBakeError::NoOverworld);
    }
    Ok(baked)
}

pub fn bake_list(
    base: &Dimensions,
    registries: &Registries,
) -> Result<Vec<(ResourceKeyBuf<DimensionKey>, DimensionEntry)>, DimensionBakeError> {
    let baked = merge(base, registries)?;
    if baked.is_empty() {
        return Err(DimensionBakeError::Empty);
    }
    Ok(baked)
}

fn merge(
    base: &Dimensions,
    registries: &Registries,
) -> Result<Vec<(ResourceKeyBuf<DimensionKey>, DimensionEntry)>, DimensionBakeError> {
    let registry = registries
        .registry::<DimensionEntry>()
        .ok_or(DimensionBakeError::RegistryNotLoaded)?;

    let mut merged = base.clone();
    for (_, name, entry) in registry.iter() {
        merged.insert(ResourceKeyBuf::from_location(name.clone()), entry.clone());
    }

    let mut baked = Vec::with_capacity(merged.len());
    for leading in LEADING {
        if let Some(entry) = merged.remove(&leading.to_buf()) {
            baked.push((leading.into(), entry));
        }
    }
    baked.extend(merged);
    Ok(baked)
}
