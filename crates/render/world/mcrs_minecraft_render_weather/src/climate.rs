use bevy::prelude::*;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrecipitationKind {
    None,
    Rain,
    Snow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiomeClimate {
    pub has_precipitation: bool,
    pub base_temperature: f32,
}

impl BiomeClimate {
    pub const RAIN_TEMPERATURE: f32 = 0.15;
    pub const LAPSE_CUTOFF_Y: i32 = 80;
    pub const LAPSE_PER_BLOCK: f32 = 0.05 / 40.0;
    const FALLBACK_TEMPERATURE: f32 = 0.8;

    #[must_use]
    pub fn temperature_at(self, y: i32) -> f32 {
        if !self.base_temperature.is_finite() {
            return Self::FALLBACK_TEMPERATURE;
        }
        if y > Self::LAPSE_CUTOFF_Y {
            self.base_temperature
                - (y.saturating_sub(Self::LAPSE_CUTOFF_Y)) as f32 * Self::LAPSE_PER_BLOCK
        } else {
            self.base_temperature
        }
    }

    #[must_use]
    pub fn precipitation_at(self, y: i32) -> PrecipitationKind {
        if !self.has_precipitation {
            return PrecipitationKind::None;
        }
        if self.temperature_at(y) < Self::RAIN_TEMPERATURE {
            PrecipitationKind::Snow
        } else {
            PrecipitationKind::Rain
        }
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct BiomeClimateTable {
    biomes: Vec<BiomeClimate>,
    generation: u64,
}

impl BiomeClimateTable {
    #[must_use]
    pub fn from_entries(biomes: Vec<BiomeClimate>) -> Self {
        Self {
            biomes,
            generation: 1,
        }
    }

    pub fn reload_from_registries(&mut self, registries: &CurrentRegistries) {
        self.biomes.clear();
        if let Some(biomes) = registries.registry::<BiomeFile>() {
            self.biomes.reserve(biomes.len());
            for (_, _, biome) in biomes.iter() {
                self.biomes.push(BiomeClimate {
                    has_precipitation: biome.has_precipitation,
                    base_temperature: biome.temperature,
                });
            }
        }
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        self.biomes.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.biomes.is_empty()
    }

    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[must_use]
    pub fn climate(&self, biome_id: u16) -> Option<BiomeClimate> {
        self.biomes.get(usize::from(biome_id)).copied()
    }

    #[must_use]
    pub fn precipitation_at(
        &self,
        biome_id: Option<u16>,
        y: i32,
        sky_light: bool,
    ) -> PrecipitationKind {
        if !sky_light {
            return PrecipitationKind::None;
        }
        let Some(climate) = biome_id.and_then(|id| self.climate(id)) else {
            return PrecipitationKind::Rain;
        };
        climate.precipitation_at(y)
    }
}

pub(crate) fn sync_biome_climate(
    registries: Res<CurrentRegistries>,
    mut table: ResMut<BiomeClimateTable>,
) {
    table.reload_from_registries(&registries);
}
