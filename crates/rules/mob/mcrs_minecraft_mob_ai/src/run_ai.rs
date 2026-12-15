use alloc::vec::Vec;
use core::error::Error;
use core::fmt;

use crate::{AiPass, Cadence, MobAi, PlayerRow, PlayerTable, think};
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_mob_view::{Intents, MobView};
use mcrs_minecraft_random::WorldSeed;

#[derive(Clone, Debug, PartialEq)]
pub struct AiRow<A> {
    pub key: EntityUuid,
    pub mob: EntityId,
    pub cadence: Cadence,
    pub wake: u64,
    pub ai: A,
    pub pending: Option<Intents>,
}

impl<A> AiRow<A> {
    #[must_use]
    pub const fn new(key: EntityUuid, mob: EntityId, cadence: Cadence, ai: A) -> Self {
        Self {
            key,
            mob,
            cadence,
            wake: cadence.next_evaluation(0),
            ai,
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
pub struct AiTick<'a, W: ?Sized> {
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

pub fn run_ai<W: ?Sized, A: MobAi<W>>(
    rows: &mut [AiRow<A>],
    tick: &AiTick<'_, W>,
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
    let pass = AiPass {
        tick: tick.tick,
        seed: tick.seed,
        max_lag: tick.max_lag,
        players: tick.players,
        world: tick.world,
    };
    let evaluations = rows
        .iter_mut()
        .zip(tick.views)
        .zip(tick.woken)
        .filter_map(|((row, view), &woken)| {
            let intents = think(
                &mut row.ai,
                &mut row.wake,
                row.cadence,
                woken,
                view,
                &pass,
                players,
            )?;
            if tick.wake == WakeMode::Poll {
                row.wake = row.cadence.evaluation_after(tick.tick);
            }
            if !intents.is_empty() {
                row.pending = Some(intents);
            }
            Some(())
        })
        .count();
    Ok(evaluations)
}
