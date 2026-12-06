use crate::footprints::Footprints;
use crate::random_tick_table::RandomTickTable;
use crate::section;
use crate::stream::{SectionStreams, StreamSeed};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_voxel::{BlockPos, ColumnPos, LocalPos, SectionPos};

#[derive(Clone, Copy, Debug)]
pub struct RandomPicks<'a> {
    pub columns: &'a [ColumnPos],
    pub hits: &'a [RandomHit],
    pub speed: u32,
    pub table: &'a RandomTickTable,
    pub footprints: &'a Footprints,
    pub seed: StreamSeed,
}

#[derive(Clone, Debug)]
pub struct RandomHit {
    pub at: BlockPos,
    pub random: LegacyRandom,
}

impl RandomHit {
    #[must_use]
    pub fn of(section: SectionPos, ticking: &[u16], pick: RandomPick) -> Option<Self> {
        let local = *ticking.get(usize::from(pick.index))?;
        Some(Self {
            at: section::block_pos(section, LocalPos::from_index(usize::from(local))),
            random: pick.random,
        })
    }
}

#[derive(Clone, Debug)]
pub struct RandomPick {
    pub index: u16,
    pub random: LegacyRandom,
}

pub fn draw_random_picks(
    section: SectionPos,
    ticking: usize,
    speed: u32,
    streams: SectionStreams,
    picks: &mut Vec<RandomPick>,
) {
    let mut random = streams.stream(section);
    let first = picks.len();
    for _ in 0..speed {
        let drawn = random.next_u32_bound(SectionPos::VOLUME as u32) as usize;
        if drawn < ticking {
            picks.push(RandomPick {
                index: drawn as u16,
                random: LegacyRandom::new(0),
            });
        }
    }
    for pick in picks.get_mut(first..).unwrap_or_default() {
        pick.random = random.fork();
    }
}
