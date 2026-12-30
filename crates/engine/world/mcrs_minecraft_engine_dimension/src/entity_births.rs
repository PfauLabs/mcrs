use bevy_ecs::prelude::With;
use bevy_ecs::system::{Query, Res, ResMut, SystemParam};
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid};
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::dimension::Dimension;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_random::WorldSeed;

#[derive(SystemParam)]
pub struct EntityBirths<'w, 's> {
    clock: Res<'w, BirthClock>,
    sequences: ResMut<'w, BirthSequences>,
    seed: Option<Res<'w, WorldSeed>>,
    dimensions: Query<'w, 's, &'static ResourceKeyBuf<DimensionKey>, With<Dimension>>,
}

impl EntityBirths<'_, '_> {
    #[must_use]
    pub fn tick(&self) -> u64 {
        self.clock.0
    }

    #[must_use]
    pub fn born(&mut self, source: &BirthSource) -> EntityUuid {
        let dimension = self.dimensions.single().map_or("", |key| key.as_str());
        let seed = self.seed.as_deref().map_or(0, |seed| seed.0);
        let tick = self.clock.0;
        source.uuid(seed, dimension, tick, self.sequences.next(tick, source))
    }
}
