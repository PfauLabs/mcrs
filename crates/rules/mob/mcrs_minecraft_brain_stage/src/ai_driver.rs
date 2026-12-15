use crate::{
    DecisionPipeline, Fact, IssuedDecisions, PlayerTable, Replica, Stage, StageConfig, TickContext,
    TileWork,
};
use alloc::vec::Vec;
use core::hash::{Hash, Hasher};
use mcrs_minecraft_brain::Cadence;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid, TileKey};
use mcrs_minecraft_mob_view::MobView;

#[derive(Clone, Debug)]
pub struct AiDriver<B> {
    stage: Stage<B>,
    replica: Replica,
    pipeline: DecisionPipeline,
    tick: u64,
    waits: u64,
}

impl<B> AiDriver<B> {
    #[must_use]
    pub fn new(config: StageConfig) -> Self {
        Self {
            pipeline: DecisionPipeline::new(&config),
            stage: Stage::new(config),
            replica: Replica::default(),
            tick: 0,
            waits: 0,
        }
    }

    pub fn begin_tick(&mut self) -> u64 {
        self.tick = self.tick.saturating_add(1);
        self.pipeline.issue(self.tick);
        self.tick
    }

    #[must_use]
    pub const fn tick(&self) -> u64 {
        self.tick
    }

    #[must_use]
    pub fn tile_of(&self, mob: EntityId) -> Option<TileKey> {
        self.stage.tile_of(mob)
    }

    #[must_use]
    pub const fn stage(&self) -> &Stage<B> {
        &self.stage
    }

    #[must_use]
    pub fn evaluations(&self) -> u64 {
        self.stage.evaluations()
    }

    pub fn hash_brains<H: Hasher>(&self, hasher: &mut H, scope: WakeScope)
    where
        B: Hash,
    {
        let mut entries: Vec<_> = self
            .stage
            .tiles()
            .flat_map(|(_, brains)| brains.iter())
            .collect();
        entries.sort_unstable_by_key(|entry| entry.key);
        for entry in entries {
            entry.mob.hash(hasher);
            if scope == WakeScope::Included {
                entry.wake.hash(hasher);
            }
            entry.brain.hash(hasher);
        }
    }

    #[must_use]
    pub const fn waits(&self) -> u64 {
        self.waits
    }

    pub fn spawn(
        &mut self,
        tile: TileKey,
        mob: EntityId,
        key: EntityUuid,
        cadence: Cadence,
        brain: B,
    ) {
        self.stage.spawn(tile, mob, key, cadence, brain);
    }

    pub fn despawn(&mut self, mob: EntityId) -> Option<B> {
        self.stage.despawn(mob)
    }

    pub fn relocate_all(&mut self, moves: impl IntoIterator<Item = (EntityId, TileKey)>) {
        self.stage.relocate_all(moves);
    }

    pub fn publish_tile(&mut self, tile: TileKey, views: Vec<MobView>) {
        self.replica.publish_tile(self.tick, tile, views);
    }

    pub fn publish_facts(&mut self, tile: TileKey, facts: impl IntoIterator<Item = Fact>) {
        self.replica.publish_facts(self.tick, tile, facts);
    }

    pub fn publish_players(&mut self, players: PlayerTable) {
        self.replica.publish_players(self.tick, players);
    }

    pub fn take_due(&mut self) -> Vec<IssuedDecisions> {
        if let Ok(due) = self.pipeline.take_due(self.tick) {
            due
        } else {
            self.waits = self.waits.saturating_add(1);
            Vec::new()
        }
    }

    pub fn run_stage<W: ?Sized>(
        &mut self,
        world: &W,
        run: impl FnOnce(&mut [TileWork<'_, B>], &TickContext<'_, W>),
    ) -> StageRun {
        let tick = self.tick;
        let evaluations_before = self.stage.evaluations();
        let cx = TickContext {
            tick,
            config: *self.stage.config(),
            replica: &self.replica,
            world,
        };
        let mut work = self.stage.work();
        run(&mut work, &cx);
        drop(work);
        let issued = self.stage.collect(tick);
        let decisions = issued.len();
        self.pipeline.ready(issued);
        self.replica.retire(tick.saturating_add(1));
        StageRun {
            decisions,
            evaluations: self.stage.evaluations().saturating_sub(evaluations_before),
            mobs: self.stage.len(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StageRun {
    pub decisions: usize,
    pub evaluations: u64,
    pub mobs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WakeScope {
    Included,
    Excluded,
}
