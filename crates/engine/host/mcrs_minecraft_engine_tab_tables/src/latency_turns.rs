use std::collections::{BTreeSet, VecDeque};
use std::hash::BuildHasher;

use mcrs_minecraft_protocol::uuid::Uuid;
use rustc_hash::FxBuildHasher;

const PERIOD_TICKS: u64 = 600;
const FIRST_ANSWERS_PER_TICK: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Turn {
    phase: u64,
    player: Uuid,
}

impl Turn {
    fn of(player: Uuid) -> Self {
        Self {
            phase: FxBuildHasher.hash_one(player) % PERIOD_TICKS,
            player,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct LatencyTurns {
    turns: BTreeSet<Turn>,
    first_answers: VecDeque<Uuid>,
    phase: u64,
}

impl LatencyTurns {
    pub(crate) fn enter(&mut self, player: Uuid) {
        self.turns.insert(Turn::of(player));
    }

    pub(crate) fn leave(&mut self, player: Uuid) {
        self.turns.remove(&Turn::of(player));
    }

    pub(crate) fn answer_first(&mut self, player: Uuid) {
        self.first_answers.push_back(player);
    }

    pub(crate) fn advance(&mut self) -> impl Iterator<Item = Uuid> {
        let phase = self.phase;
        self.phase = phase.wrapping_add(1) % PERIOD_TICKS;
        let turn = |player| Turn { phase, player };
        let due = self.turns.range(turn(Uuid::nil())..=turn(Uuid::max()));
        let first = self.first_answers.len().min(FIRST_ANSWERS_PER_TICK);
        let first = self.first_answers.drain(..first);
        first.chain(due.map(|turn| turn.player))
    }
}
