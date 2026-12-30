use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::fmt;

use serde::{Deserialize, Serialize};

use crate::chunk_generator::ChunkGenerator;
use crate::dimension_recipe::DimensionRecipe;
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
    #[serde(skip)]
    pub structures: StructureGeneration,
}

impl DimensionEntry {
    #[must_use]
    pub fn recipe(&self, seed: i64) -> DimensionRecipe {
        DimensionRecipe {
            dimension_type: self.dimension_type,
            generator: self.generator.clone(),
            seed,
            structures: self.structures,
        }
    }
}

impl mcrs_minecraft_resource::RegistryValue for DimensionEntry {
    type Registry = DimensionKey;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[serde(rename_all = "snake_case")]
pub enum StructureGeneration {
    #[default]
    On,
    Off,
}

impl From<bool> for StructureGeneration {
    fn from(generates: bool) -> Self {
        if generates { Self::On } else { Self::Off }
    }
}

pub type DimensionEntries = BTreeMap<ResourceKeyBuf<DimensionKey>, DimensionEntry>;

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
    base: &DimensionEntries,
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
    base: &DimensionEntries,
    registries: &Registries,
) -> Result<Vec<(ResourceKeyBuf<DimensionKey>, DimensionEntry)>, DimensionBakeError> {
    let baked = merge(base, registries)?;
    if baked.is_empty() {
        return Err(DimensionBakeError::Empty);
    }
    Ok(baked)
}

fn merge(
    base: &DimensionEntries,
    registries: &Registries,
) -> Result<Vec<(ResourceKeyBuf<DimensionKey>, DimensionEntry)>, DimensionBakeError> {
    let registry = registries
        .registry::<DimensionEntry>()
        .ok_or(DimensionBakeError::RegistryNotLoaded)?;

    let mut merged = base.clone();
    for (_, name, entry) in registry.iter() {
        let key = ResourceKeyBuf::from_location(name.clone());
        let structures = merged
            .get(&key)
            .map_or(entry.structures, |stated| stated.structures);
        merged.insert(
            key,
            DimensionEntry {
                structures,
                ..entry.clone()
            },
        );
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
