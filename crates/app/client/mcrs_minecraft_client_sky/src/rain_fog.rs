use bevy::prelude::*;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_volume::{BiomeVolume, LightVolume};
use mcrs_voxel::BlockPos;

const OPEN_SKY_LIGHT: u8 = 15;
const SNAP: f32 = 1e-4;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct RainFogFactor(pub(crate) f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Precipitation {
    Falls,
    None,
}

#[must_use]
pub(crate) fn rain_fog_target(rain: f32, sky_light: u8, precipitation: Precipitation) -> f32 {
    let sky = ((f32::from(sky_light.min(OPEN_SKY_LIGHT)) - 8.0) / 7.0).clamp(0.0, 1.0);
    let biome = match precipitation {
        Precipitation::Falls => 1.0,
        Precipitation::None => 0.5,
    };
    rain * sky * biome
}

#[must_use]
pub(crate) fn step_rain_fog(factor: f32, target: f32, delta_ticks: f32) -> f32 {
    let next = factor + (target - factor) * (0.2 * delta_ticks).clamp(0.0, 1.0);
    if target == 0.0 && next < SNAP {
        0.0
    } else {
        next
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CameraCell<'w> {
    store: Option<Res<'w, ColumnStore>>,
    registries: Option<Res<'w, CurrentRegistries>>,
}

impl CameraCell<'_> {
    pub(crate) fn sky_light(&self, cell: BlockPos) -> u8 {
        self.store
            .as_deref()
            .and_then(|store| store.light(cell).ok())
            .map_or(OPEN_SKY_LIGHT, |light| light & 0x0f)
    }

    pub(crate) fn precipitation(&self, cell: BlockPos) -> Precipitation {
        let falls = self
            .store
            .as_deref()
            .and_then(|store| store.biome_at(cell).ok())
            .and_then(|id| {
                let registry = self.registries.as_deref()?.registry::<BiomeFile>()?;
                registry.get(Id::checked(id, registry.values().len())?)
            })
            .is_none_or(|biome| biome.has_precipitation);
        if falls {
            Precipitation::Falls
        } else {
            Precipitation::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_follows_sky_light_and_precipitation() {
        for (name, rain, sky_light, precipitation, expected) in [
            ("CFOG-ENV-002 open sky", 1.0, 15, Precipitation::Falls, 1.0),
            (
                "CFOG-ENV-002 light 11",
                1.0,
                11,
                Precipitation::Falls,
                3.0 / 7.0,
            ),
            ("CFOG-ENV-002 light 8", 1.0, 8, Precipitation::Falls, 0.0),
            ("CFOG-ENV-002 desert", 1.0, 15, Precipitation::None, 0.5),
            ("CFOG-ENV-002 half rain", 0.5, 15, Precipitation::Falls, 0.5),
        ] {
            let target = rain_fog_target(rain, sky_light, precipitation);
            assert!((target - expected).abs() <= 1e-6, "{name}: {target}");
        }
    }

    #[test]
    fn the_factor_approaches_the_target_with_a_five_tick_time_constant() {
        for (name, start, target, delta_ticks, steps, low, high) in [
            ("CFOG-ENV-002 one tick", 0.0, 1.0, 1.0, 1, 0.2, 0.2),
            ("CFOG-ENV-002 long frame", 0.0, 0.5, 10.0, 1, 0.5, 0.5),
            ("CFOG-ENV-002 20 ticks", 0.0, 1.0, 1.0, 20, 0.98, 1.0),
            ("snap to 0 after the rain", 1.0, 0.0, 1.0, 50, 0.0, 0.0),
            ("no time passes", 0.3, 1.0, 0.0, 1, 0.3, 0.3),
        ] {
            let mut factor = start;
            for _ in 0..steps {
                factor = step_rain_fog(factor, target, delta_ticks);
            }
            assert!(
                factor >= low - 1e-6 && factor <= high + 1e-6,
                "{name}: {factor} outside [{low}, {high}]"
            );
        }
    }
}
