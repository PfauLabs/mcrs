use std::sync::Arc;

use crate::ids::require_registry;
use mcrs_minecraft_biome::climate::{ClimateCursor, ParameterList, ParameterPoint, TargetPoint};
use mcrs_minecraft_biome::parameter_list::{MultiNoiseBiomeSourceParameterList, Preset};
use mcrs_minecraft_biome::source::{MultiNoiseBiomeEntry, MultiNoiseBiomeSource};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_registries::{Diagnostic, Diagnostics, Registries};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::{Id, NarrowError};
use mcrs_minecraft_worldgen_key::registry_keys::{
    self, BIOME, Biome, MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST,
};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("registry {registry} holds no entry named {name}")]
pub struct UnknownEntry {
    pub registry: ResourceLocationBuf,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BiomeTableError {
    #[error(transparent)]
    Unknown(#[from] UnknownEntry),
    #[error(transparent)]
    Narrow(#[from] NarrowError),
    #[error("{0}")]
    NoTable(String),
}

pub trait BiomeNames {
    fn biome_named(&self, name: ResourceLocation<'_>) -> Result<Id<Biome>, UnknownEntry>;
}

impl BiomeNames for mcrs_minecraft_registries::Registry<BiomeFile> {
    fn biome_named(&self, name: ResourceLocation<'_>) -> Result<Id<Biome>, UnknownEntry> {
        self.by_name(name)
            .and_then(|id| Id::checked(id.number(), self.len()))
            .ok_or_else(|| UnknownEntry {
                registry: self.key().into(),
                name: name.to_string(),
            })
    }
}

fn narrow_biome(id: Id<Biome>) -> Result<u8, NarrowError> {
    id.narrow().map_err(|error| NarrowError {
        registry: BIOME.location().to_string(),
        ..error
    })
}

pub struct MultiNoiseBiomeTable {
    table: ParameterList<u8>,
}

impl MultiNoiseBiomeTable {
    pub fn of_preset(
        preset: Preset,
        biomes: &impl BiomeNames,
    ) -> Result<MultiNoiseBiomeTable, BiomeTableError> {
        let mut failure = None;
        let table = preset.parameter_list().try_map_values(|name| {
            match biomes
                .biome_named(*name)
                .map_err(BiomeTableError::from)
                .and_then(|id| narrow_biome(id).map_err(BiomeTableError::from))
            {
                Ok(id) => Some(id),
                Err(error) => {
                    failure.get_or_insert(error);
                    None
                }
            }
        });
        match (table, failure) {
            (Some(table), _) => Ok(MultiNoiseBiomeTable { table }),
            (None, Some(error)) => Err(error),
            (None, None) => Err(BiomeTableError::NoTable(String::from(
                "the parameter list of the preset maps to no table",
            ))),
        }
    }

    pub(crate) fn from_entries(
        entries: &[MultiNoiseBiomeEntry],
    ) -> Result<MultiNoiseBiomeTable, BiomeTableError> {
        let values: Vec<(ParameterPoint, u8)> = entries
            .iter()
            .map(|entry| {
                Ok((
                    ParameterPoint::from(&entry.parameters),
                    narrow_biome(entry.biome)?,
                ))
            })
            .collect::<Result<_, NarrowError>>()?;
        Ok(MultiNoiseBiomeTable {
            table: ParameterList::new(values),
        })
    }

    pub fn climate(&self) -> &ParameterList<u8> {
        &self.table
    }

    #[inline]
    pub fn biome_at(&self, target: TargetPoint) -> Option<u8> {
        self.table.find_value(target).copied()
    }

    #[inline]
    pub fn cursor(&self) -> ClimateCursor<'_, u8> {
        self.table.cursor()
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.len() == 0
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BiomeGrid, ClimateBox};
    use mcrs_minecraft_biome::climate::ClimateParameters;
    use mcrs_minecraft_worldgen_density_router::RouterBuild;
    use mcrs_voxel::ColumnPos;
    #[test]
    fn an_explicit_entry_list_resolves_to_the_registry_ids() {
        use mcrs_minecraft_biome::climate::ParameterRange;

        let flat = |value: f64| ClimateParameters {
            temperature: ParameterRange::Point(value),
            humidity: ParameterRange::Point(0.0),
            continentalness: ParameterRange::Point(0.0),
            erosion: ParameterRange::Point(0.0),
            depth: ParameterRange::Point(0.0),
            weirdness: ParameterRange::Point(0.0),
            offset: 0.0,
        };
        let registry =
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::biome_registry(&[
                "minecraft:swamp",
                "minecraft:plains",
                "minecraft:desert",
            ]);
        let plains = mcrs_minecraft_worldgen_generator_fixtures::support::biome_id(
            &registry,
            "minecraft:plains",
        );
        let desert = mcrs_minecraft_worldgen_generator_fixtures::support::biome_id(
            &registry,
            "minecraft:desert",
        );
        let entries = [
            MultiNoiseBiomeEntry {
                parameters: flat(-1.0),
                biome: plains,
            },
            MultiNoiseBiomeEntry {
                parameters: flat(1.0),
                biome: desert,
            },
        ];
        let table =
            MultiNoiseBiomeTable::from_entries(&entries).expect("an explicit list resolves");
        assert_eq!(table.len(), 2);
        assert_eq!(
            table.biome_at(mcrs_minecraft_biome::climate::TargetPoint::new(
                -1.0, 0.0, 0.0, 0.0, 0.0, 0.0
            )),
            Some(plains.narrow::<u8>().unwrap())
        );
        assert_eq!(
            table.biome_at(mcrs_minecraft_biome::climate::TargetPoint::new(
                1.0, 0.0, 0.0, 0.0, 0.0, 0.0
            )),
            Some(desert.narrow::<u8>().unwrap())
        );
    }

    #[test]
    fn a_biome_id_beyond_the_narrow_width_is_refused() {
        use mcrs_minecraft_biome::climate::ParameterRange;

        let last = Id::checked(256, 257).expect("the 257th biome");

        let point = ParameterRange::Point(0.0);
        let entries = [MultiNoiseBiomeEntry {
            parameters: ClimateParameters {
                temperature: point.clone(),
                humidity: point.clone(),
                continentalness: point.clone(),
                erosion: point.clone(),
                depth: point.clone(),
                weirdness: point,
                offset: 0.0,
            },
            biome: last,
        }];
        let error = MultiNoiseBiomeTable::from_entries(&entries)
            .err()
            .expect("an id of 256 does not fit a byte");
        assert!(matches!(error, BiomeTableError::Narrow(_)), "{error}");
        assert!(
            error.to_string().contains("minecraft:worldgen/biome"),
            "{error}"
        );
    }

    #[test]
    fn a_climate_tie_resolves_in_a_fill_group_as_in_the_column_alone() {
        use mcrs_minecraft_biome::climate::ParameterRange;
        use mcrs_minecraft_worldgen_density_function::DensityFunctionHolder;
        use mcrs_minecraft_worldgen_density_function::{NoiseGeneratorSettings, RouterFunctions};

        let at = |temperature: f64| ClimateParameters {
            temperature: ParameterRange::Point(temperature),
            humidity: ParameterRange::Point(0.0),
            continentalness: ParameterRange::Point(0.0),
            erosion: ParameterRange::Point(0.0),
            depth: ParameterRange::Point(0.0),
            weirdness: ParameterRange::Point(0.0),
            offset: 0.0,
        };
        let registry =
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::biome_registry(&[
                "minecraft:snowy_plains",
                "minecraft:desert",
            ]);
        let cold = mcrs_minecraft_worldgen_generator_fixtures::support::biome_id(
            &registry,
            "minecraft:snowy_plains",
        );
        let hot = mcrs_minecraft_worldgen_generator_fixtures::support::biome_id(
            &registry,
            "minecraft:desert",
        );
        let table = MultiNoiseBiomeTable::from_entries(&[
            MultiNoiseBiomeEntry {
                parameters: at(-0.5),
                biome: cold,
            },
            MultiNoiseBiomeEntry {
                parameters: at(0.5001),
                biome: hot,
            },
        ])
        .expect("an explicit list resolves");
        let tie = TargetPoint::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let warm = if table.biome_at(tie) == cold.narrow::<u8>().ok() {
            0.5
        } else {
            -0.5
        };

        let mut settings: NoiseGeneratorSettings = mcrs_minecraft_worldgen_fixtures::read(
            "noise_settings",
            &ResourceLocationBuf::minecraft("overworld").unwrap(),
        );
        settings.noise_router = RouterFunctions {
            temperature: DensityFunctionHolder::y_gradient(-64, 0, 0.0, warm),
            ..RouterFunctions::of_density(DensityFunctionHolder::ZERO)
        };
        let router = mcrs_minecraft_worldgen_density_router::RouterBuilder::new(
            &settings,
            &mcrs_minecraft_worldgen_fixtures::registry("density_function"),
            &mcrs_minecraft_worldgen_fixtures::registry("noise"),
            0,
            RouterBuild::default(),
        )
        .and_then(|builder| {
            builder.build(
                mcrs_minecraft_worldgen_generator_fixtures::support::router_blocks(
                    mcrs_minecraft_worldgen_generator_fixtures::support::corpus(),
                ),
            )
        })
        .unwrap()
        .router;
        let sections: Vec<i32> = (-4..20).collect();
        let left = ColumnPos::new(0, 0);
        let right = ColumnPos::new(1, 0);
        let group = ClimateBox::sample(&router, &table, [left, right], &sections).unwrap();
        let alone = ClimateBox::sample(&router, &table, [right], &sections).unwrap();
        assert!(
            BiomeGrid::from_window(group.window(right).unwrap()).ids
                == BiomeGrid::from_window(alone.window(right).unwrap()).ids,
            "the right column reads a tie through the history of the left one"
        );
    }
}
