use bevy_ecs::resource::Resource;
use core::num::NonZeroU8;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_random::WorldSeed;

#[derive(Resource, Debug)]
pub struct AiDriver<A: Send + Sync + 'static> {
    seed: WorldSeed,
    max_lag: u8,
    ai_for: fn(&'static EntityTypeData) -> Option<A>,
    tick: Option<u64>,
    evaluations: u64,
}

impl<A: Send + Sync + 'static> AiDriver<A> {
    #[must_use]
    pub const fn new(
        seed: WorldSeed,
        max_lag: NonZeroU8,
        ai_for: fn(&'static EntityTypeData) -> Option<A>,
    ) -> Self {
        Self {
            seed,
            max_lag: max_lag.get(),
            ai_for,
            tick: None,
            evaluations: 0,
        }
    }

    #[must_use]
    pub const fn tick(&self) -> Option<u64> {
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

    pub(crate) fn ai_for(&self, kind: &'static EntityTypeData) -> Option<A> {
        (self.ai_for)(kind)
    }

    pub(crate) fn first_tick(&self, now: u64) -> Option<u64> {
        match self.tick {
            Some(last) if last >= now => now.checked_add(1),
            _ => Some(now),
        }
    }

    pub(crate) fn begin_tick(&mut self, now: u64) -> Option<u64> {
        if self.tick.is_some_and(|last| last >= now) {
            return None;
        }
        self.tick = Some(now);
        Some(now)
    }

    pub(crate) const fn count(&mut self, evaluations: u64) -> Option<u64> {
        let Some(total) = self.evaluations.checked_add(evaluations) else {
            return None;
        };
        self.evaluations = total;
        Some(total)
    }
}
