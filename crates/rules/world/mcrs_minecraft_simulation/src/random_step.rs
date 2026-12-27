use core::mem;

use crate::SimulationVolume;
use crate::cx::Cx;
use crate::tile_task::TileTask;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts};
use mcrs_minecraft_random_tick::{RandomPicks, StreamKey, block_tile, precipitation_hits};
use mcrs_minecraft_scheduled_tick::Kinds;

pub struct TileScratch<K: Kinds> {
    pub(crate) tasks: Vec<TileTask<K>>,
    pub(crate) reruns: Vec<usize>,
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

pub(crate) fn precipitation_step<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>, picks: RandomPicks<'_>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    let mut hits = mem::take(&mut cx.shard.rain_hits);
    for group in picks
        .columns
        .chunk_by(|a, b| block_tile(*a) == block_tile(*b))
    {
        let Some(&first) = group.first() else {
            continue;
        };
        let tile = block_tile(first);
        let mut random = picks.seed.stream(cx.now, StreamKey::Precipitation { tile });
        hits.clear();
        precipitation_hits(group, picks.speed, &mut random, &mut hits);
        let behaviour = cx.behaviour;
        for hit in &hits {
            behaviour.precipitation(cx, hit.x, hit.z, &mut random);
        }
    }
    cx.shard.rain_hits = hits;
}
