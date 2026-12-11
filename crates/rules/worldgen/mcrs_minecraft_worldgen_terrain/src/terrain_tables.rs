use std::sync::Arc;

use crate::surface::{SurfaceIds, require_id};
use mcrs_minecraft_biome::parameter_list::{MultiNoiseBiomeSourceParameterList, Preset};
use mcrs_minecraft_biome::source::MultiNoiseBiomeSource;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::block_tag_keys;
use mcrs_minecraft_heightmap::HeightmapPredicates;
use mcrs_minecraft_registries::{Diagnostic, Diagnostics, Registries, Registry, Tags};
use mcrs_minecraft_resource::{Registered, RegistryValue, ResourceLocationBuf};
use mcrs_minecraft_resource_id::{Id, TagId};
use mcrs_minecraft_worldgen_carver::config::CarverConfig;
use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;
use mcrs_minecraft_worldgen_key::registry_keys::{self, MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST};
use mcrs_minecraft_worldgen_seed_map::{
    BiomeNames, BiomeTableError, EndBiomes, MultiNoiseBiomeTable,
};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum MissingTerrainTable {
    Carvers,
    PresetTables(Diagnostics),
    NoiseSettings,
}

pub struct TerrainTables {
    pub(crate) carvers: Option<Vec<Arc<[CarverConfig]>>>,
    pub(crate) preset_tables: Result<PresetBiomeTables, Diagnostics>,
    pub(crate) ids: Result<WorldIds, Diagnostics>,
    pub(crate) predicates: HeightmapPredicates,
    missing: Vec<MissingTerrainTable>,
}

pub(crate) struct WorldIds {
    pub(crate) surface: Arc<SurfaceIds>,
    pub(crate) fill: FillIds,
}

impl TerrainTables {
    #[must_use]
    pub fn build(registries: &Registries, predicates: HeightmapPredicates) -> Self {
        let mut missing = Vec::new();
        let carvers = carvers_by_biome(registries);
        let preset_tables = preset_tables(registries);
        match (&carvers, &preset_tables) {
            (None, _) => missing.push(MissingTerrainTable::Carvers),
            (Some(_), Err(diagnostics)) => {
                missing.push(MissingTerrainTable::PresetTables(diagnostics.clone()));
            }
            (Some(_), Ok(_)) => {}
        }
        if registries.registry::<NoiseGeneratorSettings>().is_none() {
            missing.push(MissingTerrainTable::NoiseSettings);
        }
        TerrainTables {
            carvers,
            preset_tables,
            ids: world_ids(registries),
            predicates,
            missing,
        }
    }

    #[must_use]
    pub fn missing(&self) -> &[MissingTerrainTable] {
        &self.missing
    }
}

fn preset_tables(registries: &Registries) -> Result<PresetBiomeTables, Diagnostics> {
    let mut diagnostics = Diagnostics::default();
    PresetBiomeTables::resolve(registries, &mut diagnostics).ok_or(diagnostics)
}

fn world_ids(registries: &Registries) -> Result<WorldIds, Diagnostics> {
    let mut diagnostics = Diagnostics::default();
    let surface = SurfaceIds::resolve(registries, &mut diagnostics);
    let fill = FillIds::resolve(registries, &mut diagnostics);
    match (surface, fill) {
        (Some(surface), Some(fill)) => Ok(WorldIds {
            surface: Arc::new(surface),
            fill,
        }),
        _ => Err(diagnostics),
    }
}

fn carvers_by_biome(registries: &Registries) -> Option<Vec<Arc<[CarverConfig]>>> {
    let carvers = registries.registry::<CarverConfig>()?;
    let carver_tags = registries.tags::<registry_keys::ConfiguredCarver>()?;
    let biomes = registries.registry::<BiomeFile>()?;
    Some(
        biomes
            .values()
            .iter()
            .map(|biome| {
                biome
                    .carvers
                    .ids(&carver_tags)
                    .filter_map(|carver| carvers.get(carver).cloned())
                    .collect()
            })
            .collect(),
    )
}

#[derive(Clone, Default)]
pub struct PresetBiomeTables {
    tables: Vec<Arc<MultiNoiseBiomeTable>>,
}

impl PresetBiomeTables {
    pub fn build<'a>(
        lists: impl IntoIterator<Item = (&'a ResourceLocationBuf, Preset)>,
        biomes: &impl BiomeNames,
        diagnostics: &mut Diagnostics,
    ) -> Option<Self> {
        let mut built: Vec<(Preset, Result<Arc<MultiNoiseBiomeTable>, BiomeTableError>)> =
            Vec::new();
        let mut tables = Vec::new();
        let mut refused = false;
        for (name, preset) in lists {
            let slot = if let Some(slot) = built.iter().position(|(built, _)| *built == preset) {
                slot
            } else {
                built.push((
                    preset,
                    MultiNoiseBiomeTable::of_preset(preset, biomes).map(Arc::new),
                ));
                built.len() - 1
            };
            let Some((_, table)) = built.get(slot) else {
                continue;
            };
            match table {
                Ok(table) => tables.push(Arc::clone(table)),
                Err(error) => {
                    refused = true;
                    diagnostics.extend([Diagnostic::Entry {
                        registry: MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST.location().into(),
                        entry: name.clone(),
                        pack: None,
                        file: None,
                        field: None,
                        message: format!("the preset {}: {error}", preset.name()),
                    }]);
                }
            }
        }
        (!refused).then_some(PresetBiomeTables { tables })
    }

    pub fn resolve(registries: &Registries, diagnostics: &mut Diagnostics) -> Option<Self> {
        let lists = require_registry::<MultiNoiseBiomeSourceParameterList>(registries, diagnostics);
        let biomes = require_registry::<BiomeFile>(registries, diagnostics);
        let (lists, biomes) = (lists?, biomes?);
        Self::build(
            lists.iter().map(|(_, name, list)| (name, list.preset)),
            biomes,
            diagnostics,
        )
    }

    pub fn get(
        &self,
        list: Id<registry_keys::MultiNoiseBiomeSourceParameterList>,
    ) -> Option<&Arc<MultiNoiseBiomeTable>> {
        self.tables.get(list.index())
    }

    pub fn table_of(
        &self,
        source: &MultiNoiseBiomeSource,
    ) -> Result<Arc<MultiNoiseBiomeTable>, BiomeTableError> {
        match source {
            MultiNoiseBiomeSource::Preset(list) => self.get(*list).cloned().ok_or_else(|| {
                BiomeTableError::NoTable(format!("no parameter list is numbered {}", list.index()))
            }),
            MultiNoiseBiomeSource::Biomes(entries) => {
                MultiNoiseBiomeTable::from_entries(entries).map(Arc::new)
            }
        }
    }
}

#[derive(Clone)]
pub struct FillIds {
    pub end: EndBiomes,
    pub uncarvable: Option<TagId<Block>>,
    pub block_tags: Tags<Block>,
}

impl FillIds {
    pub fn resolve(registries: &Registries, diagnostics: &mut Diagnostics) -> Option<Self> {
        let end = EndBiomes::from_lookup(|key| require_id(registries, key, diagnostics));
        let block_tags = require_tags::<Block>(registries, diagnostics)?;
        Some(Self {
            end: end?,
            uncarvable: block_tags.id(block_tag_keys::UNCARVABLE),
            block_tags,
        })
    }
}

fn require_registry<'a, V: RegistryValue + 'static>(
    registries: &'a Registries,
    diagnostics: &mut Diagnostics,
) -> Option<&'a Registry<V>> {
    let registry = registries.registry::<V>();
    if registry.is_none() {
        let key = <V::Registry as Registered>::REGISTRY;
        diagnostics.extend([Diagnostic::Declaration {
            registry: key.location().into(),
            message: format!("registry {key} is absent from the loaded set"),
        }]);
    }
    registry
}

fn require_tags<R: Registered>(
    registries: &Registries,
    diagnostics: &mut Diagnostics,
) -> Option<Tags<R>> {
    let tags = registries.tags::<R>();
    if tags.is_none() {
        diagnostics.extend([Diagnostic::Declaration {
            registry: R::REGISTRY.location().into(),
            message: format!(
                "tags of registry {} are absent from the loaded set",
                R::REGISTRY
            ),
        }]);
    }
    tags
}
