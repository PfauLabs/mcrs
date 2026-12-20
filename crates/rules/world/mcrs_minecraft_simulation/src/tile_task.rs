use core::cell::Cell;
use core::mem;
use core::ops::Range;
use mcrs_minecraft_collision_query::BodyView;

use crate::SimulationVolume;
use crate::cx::{Cx, TileCx, bump};
use crate::output::{OutputMark, StepOutput};
use crate::overlay::{OverlaidVolume, Overlay};
use crate::region::{Region, colour};
use crate::shard::{BlockShard, Env, StepState};
use crate::step::apply;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random_tick::{
    GameTick, RandomHit, RandomPicks, RandomTickTable, RandomTicks, block_tile,
};
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation_queue::OrderingPolicy;
use mcrs_minecraft_simulation_queue::TickQueue;
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};

pub(crate) struct TileTask<K: Kinds> {
    pub(crate) tile: ColumnPos,
    hits: Range<usize>,
    shard: BlockShard<K>,
    block_ticks: TickQueue<K::Block>,
    fluid_ticks: TickQueue<K::Fluid>,
    out: StepOutput<K>,
    overlay: Overlay,
    reruns: Vec<usize>,
}

impl<K: Kinds> TileTask<K> {
    fn new(tile: ColumnPos, hits: Range<usize>) -> Self {
        Self {
            tile,
            hits,
            shard: BlockShard::new(),
            block_ticks: TickQueue::new(),
            fluid_ticks: TickQueue::new(),
            out: StepOutput::default(),
            overlay: Overlay::default(),
            reruns: Vec::new(),
        }
    }

    pub(crate) fn plan(tasks: &mut Vec<Self>, hits: &[RandomHit]) {
        let tile_of = |hit: &RandomHit| block_tile(ColumnPos::from(SectionPos::from(hit.at)));
        let mut groups = Vec::new();
        let mut start: usize = 0;
        for group in hits.chunk_by(|a, b| tile_of(a) == tile_of(b)) {
            let Some(first) = group.first() else {
                continue;
            };
            let range = start..start.saturating_add(group.len());
            start = range.end;
            groups.push((tile_of(first), range));
        }
        groups.sort_unstable_by_key(|(tile, _)| (colour(*tile), *tile));
        tasks.truncate(groups.len());
        for (used, (tile, range)) in groups.into_iter().enumerate() {
            match tasks.get_mut(used) {
                Some(task) => {
                    task.tile = tile;
                    task.hits = range;
                }
                None => tasks.push(Self::new(tile, range)),
            }
        }
    }

    pub(crate) fn run<V, F, B, P, O>(
        &mut self,
        world: &V,
        base: &BlockShard<K>,
        base_block_ticks: &TickQueue<K::Block>,
        env: &Env<'_, F, B, P, O>,
        picks: RandomPicks<'_>,
        now: GameTick,
    ) where
        V: SimulationVolume,
        F: BlockFacts<K>,
        B: BlockBehaviour<K>,
        O: BodyView,
        P: OrderingPolicy,
    {
        self.shard.chain.reset();
        let region = Region::of(self.tile);
        let mut volume = OverlaidVolume {
            world,
            region,
            overlay: &mut self.overlay,
            last: Cell::default(),
        };
        let state = StepState {
            shard: &mut self.shard,
            block_ticks: &mut self.block_ticks,
            fluid_ticks: &mut self.fluid_ticks,
        };
        let mut cx = Cx::new(state, &mut volume, &mut self.out, env, now);
        cx.task = Some(TileCx {
            region,
            base,
            base_block_ticks,
            footprints: picks.footprints,
            overflowed: false,
        });
        for index in self.hits.clone() {
            random_hit(&mut cx, index, picks, &mut self.reruns);
        }
    }

    pub(crate) fn commit<V, F, B, P, O>(
        &mut self,
        state: StepState<'_, K>,
        volume: &mut V,
        env: &Env<'_, F, B, P, O>,
        out: &mut StepOutput<K>,
        now: GameTick,
        reruns: &mut Vec<usize>,
    ) where
        V: SimulationVolume,
        F: BlockFacts<K>,
        B: BlockBehaviour<K>,
        O: BodyView,
        P: OrderingPolicy,
    {
        for write in &self.out.writes {
            if volume.set_block(write.pos, write.new).is_err() {
                bump(&mut out.report.refused_sets);
            }
        }
        self.overlay.clear();
        out.writes.append(&mut self.out.writes);
        out.destroyed.append(&mut self.out.destroyed);
        out.outcomes.append(&mut self.out.outcomes);
        out.report.absorb(self.out.report);
        let mut cx = Cx::new(state, volume, out, env, now);
        for mut message in self.out.outbound.drain(..) {
            message.stamp = cx.shard.clock.stamp(now);
            apply(&mut cx, message, &[]);
        }
        self.out.clear();
        reruns.append(&mut self.reruns);
    }
}

fn random_hit<K, V, F, B, O>(
    cx: &mut Cx<'_, K, V, F, B, O>,
    index: usize,
    picks: RandomPicks<'_>,
    reruns: &mut Vec<usize>,
) where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    let Some(hit) = picks.hits.get(index) else {
        return;
    };
    let mark = cx.out.mark();
    random_pick(cx, hit.at, &mut hit.random.clone(), picks.table);
    if cx
        .task
        .as_mut()
        .is_some_and(|task| mem::take(&mut task.overflowed))
    {
        undo(cx, mark);
        reruns.push(index);
    }
}

fn undo<K, V, F, B, O>(cx: &mut Cx<'_, K, V, F, B, O>, mark: OutputMark)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    let writes = cx.out.writes.get(mark.writes..).unwrap_or_default();
    for write in writes.iter().rev() {
        if cx.volume.set_block(write.pos, write.old).is_err() {
            bump(&mut cx.out.report.refused_sets);
        }
    }
    cx.out.truncate(mark);
    cx.shard.chain.reset();
}

pub(crate) fn random_pick<K, V, F, B, O>(
    cx: &mut Cx<'_, K, V, F, B, O>,
    at: BlockPos,
    random: &mut LegacyRandom,
    table: &RandomTickTable,
) where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    let Ok(state) = cx.volume.block(at) else {
        return;
    };
    let kinds = table.kinds(state);
    if kinds.is_empty() || !cx.fits(at, state) {
        return;
    }
    let behaviour = cx.behaviour;
    if kinds.contains(RandomTicks::BLOCK) {
        behaviour.random_tick(cx, at, state, random);
    }
    if kinds.contains(RandomTicks::FLUID)
        && let Some(fluid) = cx.facts.fluid_of(state)
    {
        behaviour.fluid_random_tick(cx, at, state, fluid, random);
    }
}
