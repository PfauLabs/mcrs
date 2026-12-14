use glam::IVec3;
use mcrs_minecraft_biome::climate::{ClimateCursor, ParameterList, ParameterPoint, TargetPoint};
use mcrs_minecraft_biome::parameter_list::Preset;
use mcrs_minecraft_biome::source::MultiNoiseBiomeEntry;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_noise::sample_grid::{GridStep, SampleGrid};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::{Id, NarrowError};
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_key::registry_keys::{BIOME, Biome};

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

    pub fn from_entries(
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

pub fn climate_target_at(
    router: &NoiseRouter,
    ws: &mut Workspace,
    quart_x: i32,
    quart_y: i32,
    quart_z: i32,
) -> TargetPoint {
    let volume = SampleGrid::new(
        IVec3::ONE,
        IVec3::new(quart_x * 4, quart_y * 4, quart_z * 4),
        GridStep::ONE,
    );
    let mut values = [0.0f32; 6];
    router.fill_climate(ws, &volume, &mut values);
    TargetPoint::new(
        values[0], values[1], values[2], values[3], values[4], values[5],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_biome::climate::ClimateParameters;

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
        let plains = Id::checked(1, 3).expect("the second of three biomes");
        let desert = Id::checked(2, 3).expect("the third of three biomes");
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
}
