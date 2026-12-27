use core::mem;
use core::ops::Range;

use crate::SimulationVolume;
use crate::cx::{Cx, bump};
use crate::output::{OutputMark, StepOutput};
use crate::overlay::Overlay;
use crate::region::colour;
use crate::shard::BlockShard;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random_tick::{
    RandomHit, RandomPicks, RandomTickTable, RandomTicks, block_tile,
};
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation_queue::TickQueue;
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};

pub(crate) struct TileTask<K: Kinds> {
    pub(crate) tile: ColumnPos,
    pub(crate) hits: Range<usize>,
    pub(crate) shard: BlockShard<K>,
    pub(crate) block_ticks: TickQueue<K::Block>,
    pub(crate) fluid_ticks: TickQueue<K::Fluid>,
    pub(crate) out: StepOutput<K>,
    pub(crate) overlay: Overlay,
    pub(crate) reruns: Vec<usize>,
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
}

pub(crate) fn random_hit<K, V, F, B>(
    cx: &mut Cx<'_, K, V, F, B>,
    index: usize,
    picks: RandomPicks<'_>,
    reruns: &mut Vec<usize>,
) where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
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

fn undo<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>, mark: OutputMark)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    while cx.out.writes.len() > mark.writes
        && let Some(write) = cx.out.writes.pop()
    {
        if cx.volume.set_block(write.pos, write.old).is_err() {
            bump(&mut cx.out.report.refused_sets);
        }
    }
    cx.out.truncate(mark);
    cx.shard.chain.reset();
}

pub(crate) fn random_pick<K, V, F, B>(
    cx: &mut Cx<'_, K, V, F, B>,
    at: BlockPos,
    random: &mut LegacyRandom,
    table: &RandomTickTable,
) where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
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
