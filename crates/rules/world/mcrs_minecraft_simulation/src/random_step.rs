use core::mem;
use mcrs_minecraft_collision_query::BodyView;

use crate::SimulationVolume;
use crate::cx::Cx;
use crate::output::StepOutput;
use crate::region::colour;
use crate::shard::{Env, StepState};
use crate::tile_task::TileTask;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts};
use mcrs_minecraft_random_tick::{
    GameTick, RandomPicks, Spread, StreamKey, block_tile, precipitation_hits,
};
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation_queue::OrderingPolicy;

pub struct TileScratch<K: Kinds> {
    tasks: Vec<TileTask<K>>,
    reruns: Vec<usize>,
}

impl<K: Kinds> TileScratch<K> {
    pub fn new() -> Self {
        Self::default()
    }
}

impl<K: Kinds> Default for TileScratch<K> {
    fn default() -> Self {
        Self {
            tasks: Vec::new(),
            reruns: Vec::new(),
        }
    }
}

pub struct TileRun<'a, K: Kinds, S> {
    pub scratch: &'a mut TileScratch<K>,
    pub spread: &'a S,
}

pub fn random_step<K, V, F, B, P, S, O>(
    mut state: StepState<'_, K>,
    now: GameTick,
    volume: &mut V,
    env: &Env<'_, F, B, P, O>,
    picks: RandomPicks<'_>,
    out: &mut StepOutput<K>,
    tiles: TileRun<'_, K, S>,
) where
    K: Kinds,
    V: SimulationVolume + Sync,
    F: BlockFacts<K> + Sync,
    B: BlockBehaviour<K>,
    O: BodyView + Sync,
    P: OrderingPolicy,
    S: Spread,
{
    state.shard.chain.reset();
    let mut cx = Cx::new(state.reborrow(), volume, out, env, now);
    cx.precipitation_step(picks);

    let TileRun { scratch, spread } = tiles;
    let TileScratch { tasks, reruns } = scratch;
    TileTask::plan(tasks, picks.hits);
    for phase in tasks.chunk_by_mut(|a, b| colour(a.tile) == colour(b.tile)) {
        let (world, base, base_block_ticks) = (&*volume, &*state.shard, &*state.block_ticks);
        spread.spread(phase, &|task: &mut TileTask<K>| {
            task.run(world, base, base_block_ticks, env, picks, now);
        });
        for task in phase {
            task.commit(state.reborrow(), volume, env, out, now, reruns);
        }
    }

    reruns.sort_unstable();
    out.report.random_reruns = out
        .report
        .random_reruns
        .saturating_add(u32::try_from(reruns.len()).unwrap_or(u32::MAX));
    let mut cx = Cx::new(state, volume, out, env, now);
    for hit in reruns.iter().filter_map(|&index| picks.hits.get(index)) {
        cx.random_pick(hit.at, &mut hit.random.clone(), picks.table);
    }
    reruns.clear();
}

impl<K, V, F, B, O> Cx<'_, K, V, F, B, O>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    fn precipitation_step(&mut self, picks: RandomPicks<'_>) {
        let mut hits = mem::take(&mut self.shard.rain_hits);
        for group in picks
            .columns
            .chunk_by(|a, b| block_tile(*a) == block_tile(*b))
        {
            let Some(&first) = group.first() else {
                continue;
            };
            let tile = block_tile(first);
            let mut random = picks
                .seed
                .stream(self.now, StreamKey::Precipitation { tile });
            hits.clear();
            precipitation_hits(group, picks.speed, &mut random, &mut hits);
            let behaviour = self.behaviour;
            for hit in &hits {
                behaviour.precipitation(self, hit.x, hit.z, &mut random);
            }
        }
        self.shard.rain_hits = hits;
    }
}
