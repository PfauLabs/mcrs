use bevy_ecs::resource::Resource;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_random::WorldSeed;

#[derive(Resource, Debug)]
pub struct AiDriver<A: Send + Sync + 'static> {
    seed: WorldSeed,
    ai_for: fn(&'static EntityTypeData) -> Option<A>,
    tick: Option<u64>,
}

impl<A: Send + Sync + 'static> AiDriver<A> {
    #[must_use]
    pub const fn new(seed: WorldSeed, ai_for: fn(&'static EntityTypeData) -> Option<A>) -> Self {
        Self {
            seed,
            ai_for,
            tick: None,
        }
    }

    #[must_use]
    pub const fn tick(&self) -> Option<u64> {
        self.tick
    }

    pub(crate) const fn seed(&self) -> WorldSeed {
        self.seed
    }

    pub(crate) fn ai_for(&self, kind: &'static EntityTypeData) -> Option<A> {
        (self.ai_for)(kind)
    }

    pub(crate) fn begin_tick(&mut self, now: u64) -> Option<u64> {
        if self.tick.is_some_and(|last| last >= now) {
            return None;
        }
        self.tick = Some(now);
        Some(now)
    }
}
