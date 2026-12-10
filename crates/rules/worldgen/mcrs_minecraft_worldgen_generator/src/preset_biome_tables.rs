use std::sync::Arc;

use crate::ids::require_registry;
use mcrs_minecraft_biome::parameter_list::{MultiNoiseBiomeSourceParameterList, Preset};
use mcrs_minecraft_biome::source::MultiNoiseBiomeSource;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_registries::{Diagnostic, Diagnostics, Registries};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_key::registry_keys::{self, MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST};
use mcrs_minecraft_worldgen_seed_map::{BiomeNames, BiomeTableError, MultiNoiseBiomeTable};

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
