use alloc::vec::Vec;
use core::error::Error;
use core::fmt;

use crate::{Cadence, MobBrain, PlayerRow, PlayerTable, Turn, think};
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_mob_view::{Intents, MobView};
use mcrs_minecraft_random::WorldSeed;

#[derive(Clone, Debug, PartialEq)]
pub struct BrainRow<B> {
    pub key: EntityUuid,
    pub mob: EntityId,
    pub cadence: Cadence,
    pub wake: u64,
    pub brain: B,
    pub pending: Option<Intents>,
}

impl<B> BrainRow<B> {
    #[must_use]
    pub const fn new(key: EntityUuid, mob: EntityId, cadence: Cadence, brain: B) -> Self {
        Self {
            key,
            mob,
            cadence,
            wake: cadence.next_evaluation(0),
            brain,
            pending: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WakeMode {
    Sleep,
    Poll,
}

#[derive(Debug)]
pub struct BrainTick<'a, W: ?Sized> {
    pub tick: u64,
    pub seed: WorldSeed,
    pub max_lag: u8,
    pub wake: WakeMode,
    pub views: &'a [MobView],
    pub woken: &'a [bool],
    pub players: &'a PlayerTable,
    pub world: &'a W,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowMismatch {
    Count,
    View { row: usize },
}

impl fmt::Display for RowMismatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Count => {
                formatter.write_str("the rows, the views and the woken flags differ in count")
            }
            Self::View { row } => write!(formatter, "the view of row {row} is of another mob"),
        }
    }
}

impl Error for RowMismatch {}

pub fn run_brains<W: ?Sized, B: MobBrain<W>>(
    rows: &mut [BrainRow<B>],
    tick: &BrainTick<'_, W>,
    players: &mut Vec<PlayerRow>,
) -> Result<usize, RowMismatch> {
    if rows.len() != tick.views.len() || rows.len() != tick.woken.len() {
        return Err(RowMismatch::Count);
    }
    if let Some(row) = rows
        .iter()
        .zip(tick.views)
        .position(|(row, view)| row.mob != view.mob || row.key != view.key)
    {
        return Err(RowMismatch::View { row });
    }
    let mut evaluations = 0;
    for ((row, view), &woken) in rows.iter_mut().zip(tick.views).zip(tick.woken) {
        players.clear();
        if (woken || row.wake <= tick.tick) && row.cadence.is_full_evaluation(tick.tick) {
            tick.players
                .collect_near(view.position, row.brain.rules().player_range, players);
        }
        let turn = Turn {
            tick: tick.tick,
            seed: tick.seed,
            max_lag: tick.max_lag,
            cadence: row.cadence,
            view,
            players: players.as_slice(),
            world: tick.world,
        };
        let Some(intents) = think(&mut row.brain, &mut row.wake, row.cadence, woken, &turn) else {
            continue;
        };
        evaluations += 1;
        if tick.wake == WakeMode::Poll {
            row.wake = turn.next_evaluation();
        }
        if !intents.is_empty() {
            row.pending = Some(intents);
        }
    }
    Ok(evaluations)
}
