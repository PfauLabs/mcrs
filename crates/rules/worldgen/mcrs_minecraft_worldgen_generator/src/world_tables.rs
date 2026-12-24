use fixedbitset::FixedBitSet;
use std::borrow::Cow;
use std::collections::BTreeMap;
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
use mcrs_minecraft_worldgen_feature::compile::LoadedFeatures;
use mcrs_minecraft_worldgen_feature::pool::TemplatePool;
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature, ProcessorList};
use mcrs_minecraft_worldgen_feature::template::{PaletteState, Template};
use mcrs_minecraft_worldgen_structure::frozen::FrozenStructures;
use mcrs_minecraft_worldgen_structure::{Structure, StructureSet};

use crate::features::{biome_set, possible_biomes};
use crate::structures::StructureFreezeError;
use crate::structures::{StructureInputs, VariantInputs, freeze, placed_structures};
use mcrs_minecraft_worldgen_feature::template::resolve_palette_state;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum WorldTablesError {
    #[error("the loaded registries cannot list their spawn conditions: {0}")]
    SpawnConditions(SpawnSelectorsError),
    #[error("the structure registries do not resolve: {0}")]
    StructureFreeze(StructureFreezeError),
    #[error("the biome source names a biome or a parameter list that no registry holds")]
    UnknownBiomeSource,
    #[error(transparent)]
    Missing(MissingTable),
}

pub struct WorldgenInputs<'a> {
    pub registries: &'a Registries,
    pub blocks: &'a Blocks,
    pub templates: BTreeMap<ResourceLocationBuf, Template>,
    pub structure_sources: Vec<&'a BiomeSource>,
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
    pub(crate) structures: Arc<FrozenStructures>,
    pub(crate) features: FeatureSources,
}

pub(crate) struct FeatureSources {
    pub(crate) loaded: LoadedFeatures,
    pub(crate) placed_tags: Tags<mcrs_minecraft_worldgen_key::registry_keys::PlacedFeature>,
    pub(crate) climate: BTreeMap<ResourceLocationBuf, BiomeClimate>,
}

impl WorldTables {
    pub fn build(inputs: WorldgenInputs<'_>) -> Result<Self, WorldTablesError> {
        let WorldgenInputs {
            registries,
            blocks,
            templates,
            structure_sources,
        } = inputs;
        let parameter_lists =
            parameter_lists_of(registries).unwrap_or_else(|| Arc::from(Vec::new()));
        let dimensions = structure_sources
            .into_iter()
            .map(|source| {
                possible_biomes(source, registries, &parameter_lists)
                    .map(|biomes| biome_set(registries, &biomes))
                    .ok_or(WorldTablesError::UnknownBiomeSource)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let structures = freeze_structures(registries, blocks, &templates, &dimensions)?
            .ok_or(WorldTablesError::Missing(MissingTable::Structures))?;
        let features = feature_sources(registries, templates)
            .ok_or(WorldTablesError::Missing(MissingTable::Features))?;
        Ok(WorldTables {
            parameter_lists,
            structures: Arc::new(structures),
            features,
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

fn freeze_structures(
    registries: &Registries,
    blocks: &Blocks,
    templates: &BTreeMap<ResourceLocationBuf, Template>,
    dimensions: &[FixedBitSet],
) -> Result<Option<FrozenStructures>, WorldTablesError> {
    let (Some(sets), Some(structures), Some(pools), Some(_)) = (
        registries.registry::<StructureSet>(),
        registries.registry::<Structure>(),
        registries.registry::<TemplatePool>(),
        registries.registry::<BiomeFile>(),
    ) else {
        return Ok(None);
    };
    let sets = named_entries(sets);
    let structures = named_entries(structures);
    let pools = named_entries(pools);
    let placed = placed_structures(registries, &sets, &structures, dimensions)
        .map_err(WorldTablesError::StructureFreeze)?;
    let template = |id: &ResourceLocationBuf| templates.get(id).map(Cow::Borrowed);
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
        placed: &placed,
        template: &template,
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
    Ok(Some(frozen))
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

fn loaded_features(
    registries: &Registries,
    templates: BTreeMap<ResourceLocationBuf, Template>,
) -> Option<LoadedFeatures> {
    Some(LoadedFeatures {
        features: named_entries(registries.registry::<Feature>()?),
        placed_features: named_entries(registries.registry::<PlacedFeature>()?),
        templates,
        processor_lists: named_entries(registries.registry::<ProcessorList>()?),
        block_state_providers: named_providers(registries, registries.registry()?),
        placed_feature_tags: placed_feature_tags(registries, &registries.tags()?),
    })
}

fn feature_sources(
    registries: &Registries,
    templates: BTreeMap<ResourceLocationBuf, Template>,
) -> Option<FeatureSources> {
    let loaded = loaded_features(registries, templates)?;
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
