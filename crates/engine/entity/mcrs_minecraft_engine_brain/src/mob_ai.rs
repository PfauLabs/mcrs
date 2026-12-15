use bevy_ecs::resource::Resource;
use core::num::NonZeroU8;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_random::WorldSeed;

#[derive(Resource, Debug)]
pub struct MobAi<B: Send + Sync + 'static> {
    seed: WorldSeed,
    max_lag: u8,
    brain_for: fn(&'static EntityTypeData) -> Option<B>,
    tick: u64,
    evaluations: u64,
}

impl<B: Send + Sync + 'static> MobAi<B> {
    #[must_use]
    pub const fn new(
        seed: WorldSeed,
        max_lag: NonZeroU8,
        brain_for: fn(&'static EntityTypeData) -> Option<B>,
    ) -> Self {
        Self {
            seed,
            max_lag: max_lag.get(),
            brain_for,
            tick: 0,
            evaluations: 0,
        }
    }

    #[must_use]
    pub const fn tick(&self) -> u64 {
        self.tick
    }

    #[must_use]
    pub const fn evaluations(&self) -> u64 {
        self.evaluations
    }

    pub(crate) const fn seed(&self) -> WorldSeed {
        self.seed
    }

    pub(crate) const fn max_lag(&self) -> u8 {
        self.max_lag
    }

    pub(crate) fn brain_for(&self, kind: &'static EntityTypeData) -> Option<B> {
        (self.brain_for)(kind)
    }

    pub(crate) const fn next_tick(&self) -> Option<u64> {
        self.tick.checked_add(1)
    }

    pub(crate) const fn begin_tick(&mut self) -> Option<u64> {
        let Some(tick) = self.next_tick() else {
            return None;
        };
        self.tick = tick;
        Some(tick)
    }

    pub(crate) const fn count(&mut self, evaluations: u64) -> Option<u64> {
        let Some(total) = self.evaluations.checked_add(evaluations) else {
            return None;
        };
        self.evaluations = total;
        Some(total)
    }
}
