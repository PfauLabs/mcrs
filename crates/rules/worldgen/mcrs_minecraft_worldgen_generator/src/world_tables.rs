use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mcrs_minecraft_biome::TemperatureModifier;
use mcrs_minecraft_biome::biome_climate::BiomeClimate;
use mcrs_minecraft_biome::parameter_list::{ParameterLists, parameter_lists_of};
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_predicate::provider::DirectBlockStateProvider;
use mcrs_minecraft_entity_data_key::registry_keys::{CatSoundVariant, ChickenSoundVariant};
use mcrs_minecraft_registries::{Named, Namer, Registries, Registry, Resolve, Tags};
use mcrs_minecraft_resource::{Registered, RegistryValue, ResourceLocationBuf};
use mcrs_minecraft_variant_file::variant::{
    CatVariantFile, ChickenVariantFile, SpawnSelectorsError, ZombieNautilusVariantFile,
    spawn_selectors,
};
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_minecraft_worldgen_feature::compile::LoadedFeatures;
use mcrs_minecraft_worldgen_feature::pool::TemplatePool;
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature, ProcessorList};
use mcrs_minecraft_worldgen_feature::template::PaletteState;
use mcrs_minecraft_worldgen_structure::frozen::{
    DimensionStructureTables, FrozenElement, FrozenStructures,
};
use mcrs_minecraft_worldgen_structure::{Structure, StructureSet};

use crate::feature_program::{placed_of, reachable_elements};
use crate::feature_templates::FeatureTemplates;
use crate::features::decoration_steps;
use crate::features::{biome_set, possible_biomes};
use crate::structures::{SetResolveError, StructureFreezeError, Templates};
use crate::structures::{StructureInputs, VariantInputs, freeze, live_sets};
use mcrs_minecraft_worldgen_feature::template::resolve_palette_state;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum WorldTablesError {
    #[error("the loaded registries cannot list their spawn conditions: {0}")]
    SpawnConditions(SpawnSelectorsError),
    #[error("the structure registries do not resolve: {0}")]
    StructureFreeze(StructureFreezeError),
    #[error("the structure sets of {dimension} do not resolve: {reason}")]
    StructureSets {
        dimension: ResourceLocationBuf,
        reason: SetResolveError,
    },
    #[error(
        "the biome source of {dimension} names a biome or a parameter list that no registry holds"
    )]
    UnknownBiomeSource { dimension: ResourceLocationBuf },
    #[error(transparent)]
    Missing(MissingTable),
}

pub struct DimensionInputs<'a> {
    pub name: &'a ResourceLocationBuf,
    pub generator: &'a ChunkGenerator,
    pub structures: DimensionStructureTables,
    pub min_y: i32,
    pub section_count: u32,
}

pub struct StructureSource<'a> {
    pub dimension: &'a ResourceLocationBuf,
    pub biomes: &'a BiomeSource,
    pub structures: StructureGeneration,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MissingTable {
    #[error("the registries declare no structure set, structure, template pool or biome registry")]
    Structures,
    #[error(
        "the registries declare no feature, placed feature, processor list, block state provider or biome registry"
    )]
    Features,
}

pub struct WorldTables {
    pub(crate) parameter_lists: ParameterLists,
    pub(crate) features: FeatureSources,
}

pub(crate) struct FeatureSources {
    pub(crate) loaded: LoadedFeatures,
    pub(crate) placed_tags: Tags<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>,
    pub(crate) climate: BTreeMap<ResourceLocationBuf, BiomeClimate>,
}

impl WorldTables {
    pub fn build<T>(
        registries: &Registries,
        dimensions: &[DimensionInputs<'_>],
        templates: &T,
    ) -> Result<Self, WorldTablesError>
    where
        T: Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
    {
        let parameter_lists = loaded_parameter_lists(registries);
        let mut features =
            feature_sources(registries).ok_or(WorldTablesError::Missing(MissingTable::Features))?;
        let names = feature_templates(registries, &parameter_lists, &features, dimensions)?;
        if !names.is_empty() {
            features.loaded.templates = templates(&names);
        }
        Ok(WorldTables {
            parameter_lists,
            features,
        })
    }
}

fn loaded_parameter_lists(registries: &Registries) -> ParameterLists {
    parameter_lists_of(registries).unwrap_or_else(|| Arc::from(Vec::new()))
}

fn feature_templates(
    registries: &Registries,
    parameter_lists: &ParameterLists,
    features: &FeatureSources,
    dimensions: &[DimensionInputs<'_>],
) -> Result<BTreeSet<ResourceLocationBuf>, WorldTablesError> {
    let biome_files = registries.registry::<BiomeFile>();
    let mut reached = FeatureTemplates::new(&features.loaded);
    for dimension in dimensions {
        let ChunkGenerator::Noise(generator) = dimension.generator else {
            continue;
        };
        let biomes = possible_biomes(&generator.biome_source, registries, parameter_lists)
            .ok_or_else(|| WorldTablesError::UnknownBiomeSource {
                dimension: dimension.name.clone(),
            })?;
        for biome in biomes
            .iter()
            .filter_map(|name| biome_files.and_then(|files| files.get(files.by_name(name)?)))
        {
            let steps = decoration_steps(&biome.features, registries, &features.placed_tags);
            steps
                .iter()
                .flatten()
                .for_each(|placed| reached.reach(placed));
        }
        let frozen = &dimension.structures.frozen;
        for element in reachable_elements(frozen, &placed_of(&dimension.structures)).ones() {
            if let Some(FrozenElement::Feature { feature, .. }) = frozen.elements.get(element) {
                reached.reach(feature);
            }
        }
    }
    Ok(reached.names)
}

pub struct WorldStructures {
    frozen: Arc<FrozenStructures>,
}

impl WorldStructures {
    pub fn freeze<T>(
        registries: &Registries,
        blocks: &Blocks,
        templates: &T,
    ) -> Result<Self, WorldTablesError>
    where
        T: Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
    {
        let structures = registries
            .registry::<Structure>()
            .ok_or(WorldTablesError::Missing(MissingTable::Structures))?;
        let all: BTreeSet<ResourceLocationBuf> =
            structures.iter().map(|(_, name, _)| name.clone()).collect();
        let freeze = |placed: &BTreeSet<ResourceLocationBuf>| {
            freeze_structures(registries, blocks, templates, placed)
        };
        let frozen = match freeze(&all) {
            Ok(frozen) => frozen,
            Err(error) => {
                freeze(&BTreeSet::new())?;
                let sound: BTreeSet<ResourceLocationBuf> = all
                    .iter()
                    .filter(|name| match freeze(&BTreeSet::from([(*name).clone()])) {
                        Ok(_) => true,
                        Err(error) => {
                            tracing::error!(structure = %name, %error, "the structure does not freeze");
                            false
                        }
                    })
                    .cloned()
                    .collect();
                if sound.len() == all.len() {
                    return Err(error);
                }
                freeze(&sound)?
            }
        };
        Ok(Self {
            frozen: Arc::new(frozen),
        })
    }

    pub fn dimension(
        &self,
        registries: &Registries,
        source: &StructureSource<'_>,
    ) -> Result<DimensionStructureTables, WorldTablesError> {
        let live = match source.structures {
            StructureGeneration::On => {
                let parameter_lists = loaded_parameter_lists(registries);
                let biomes = possible_biomes(source.biomes, registries, &parameter_lists)
                    .ok_or_else(|| WorldTablesError::UnknownBiomeSource {
                        dimension: source.dimension.clone(),
                    })?;
                live_sets(&self.frozen, &biome_set(registries, &biomes)).map_err(|reason| {
                    WorldTablesError::StructureSets {
                        dimension: source.dimension.clone(),
                        reason,
                    }
                })?
            }
            StructureGeneration::Off => Vec::new(),
        };
        tracing::info!(
            dimension = %source.dimension,
            live_sets = live.len(),
            candidates = live.iter().map(|(_, structures)| structures.len()).sum::<usize>(),
            "resolved the structure sets"
        );
        Ok(DimensionStructureTables {
            frozen: Arc::clone(&self.frozen),
            live,
        })
    }
}

fn named_entries<V: RegistryValue + Clone>(
    registry: &Registry<V>,
) -> BTreeMap<ResourceLocationBuf, V> {
    registry
        .iter()
        .map(|(_, name, value)| (name.clone(), value.clone()))
        .collect()
}

fn names<R: Registered>(registries: &Registries) -> Vec<ResourceLocationBuf> {
    registries
        .entries::<R>()
        .map(|entries| entries.names().iter().cloned().collect())
        .unwrap_or_default()
}

fn freeze_structures<T>(
    registries: &Registries,
    blocks: &Blocks,
    templates: &T,
    placed: &BTreeSet<ResourceLocationBuf>,
) -> Result<FrozenStructures, WorldTablesError>
where
    T: Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
{
    let (Some(sets), Some(structures), Some(pools), Some(_)) = (
        registries.registry::<StructureSet>(),
        registries.registry::<Structure>(),
        registries.registry::<TemplatePool>(),
        registries.registry::<BiomeFile>(),
    ) else {
        return Err(WorldTablesError::Missing(MissingTable::Structures));
    };
    let sets = named_entries(sets);
    let structures = named_entries(structures);
    let pools = named_entries(pools);
    let resolve = |state: &PaletteState| resolve_palette_state(&blocks.0, state);
    let cats =
        spawn_selectors::<CatVariantFile>(registries).map_err(WorldTablesError::SpawnConditions)?;
    let chickens = spawn_selectors::<ChickenVariantFile>(registries)
        .map_err(WorldTablesError::SpawnConditions)?;
    let zombie_nautiluses = spawn_selectors::<ZombieNautilusVariantFile>(registries)
        .map_err(WorldTablesError::SpawnConditions)?;
    let cat_sounds = names::<CatSoundVariant>(registries);
    let chicken_sounds = names::<ChickenSoundVariant>(registries);
    let frozen = freeze(&StructureInputs {
        sets: &sets,
        structures: &structures,
        pools: &pools,
        placed,
        templates,
        resolve: &resolve,
        registries,
        variants: &VariantInputs {
            cats: Some(&cats),
            cat_sounds: &cat_sounds,
            chickens: Some(&chickens),
            chicken_sounds: &chicken_sounds,
            zombie_nautiluses: Some(&zombie_nautiluses),
        },
    })
    .map_err(WorldTablesError::StructureFreeze)?;
    tracing::info!(
        sets = frozen.sets.len(),
        structures = frozen.structures.len(),
        pools = frozen.pools.len(),
        templates = frozen.templates.len(),
        "froze the structure registries"
    );
    Ok(frozen)
}

fn placed_feature_tags(
    registries: &Registries,
    tags: &Tags<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>,
) -> BTreeMap<ResourceLocationBuf, Vec<ResourceLocationBuf>> {
    tags.iter()
        .map(|(tag, name)| {
            let members = tags
                .members(tag)
                .filter_map(|id| Namer::name(registries, id).cloned())
                .collect();
            (name.clone(), members)
        })
        .collect()
}

fn named_providers(
    registries: &Registries,
    providers: &Registry<DirectBlockStateProvider>,
) -> BTreeMap<ResourceLocationBuf, DirectBlockStateProvider<Named>> {
    providers
        .iter()
        .filter_map(|(_, name, provider)| match provider.name(registries) {
            Ok(provider) => Some((name.clone(), provider)),
            Err(error) => {
                tracing::error!(%name, %error, "a block state provider cannot be named");
                None
            }
        })
        .collect()
}

fn loaded_features(registries: &Registries) -> Option<LoadedFeatures> {
    Some(LoadedFeatures {
        features: named_entries(registries.registry::<Feature>()?),
        placed_features: named_entries(registries.registry::<PlacedFeature>()?),
        templates: Templates::new(),
        processor_lists: named_entries(registries.registry::<ProcessorList>()?),
        block_state_providers: named_providers(registries, registries.registry()?),
        placed_feature_tags: placed_feature_tags(registries, &registries.tags()?),
    })
}

fn feature_sources(registries: &Registries) -> Option<FeatureSources> {
    let loaded = loaded_features(registries)?;
    let placed_tags =
        registries.tags::<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>()?;
    let climate = registries
        .registry::<BiomeFile>()?
        .iter()
        .map(|(_, name, biome)| {
            (
                name.clone(),
                BiomeClimate {
                    base_temperature: biome.temperature,
                    frozen: biome.temperature_modifier == Some(TemperatureModifier::Frozen),
                    has_precipitation: biome.has_precipitation,
                },
            )
        })
        .collect();
    Some(FeatureSources {
        loaded,
        placed_tags,
        climate,
    })
}
