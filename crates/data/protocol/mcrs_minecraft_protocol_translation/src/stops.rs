use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_translation_core::{Direction, Domain, Phase, renumber};

use crate::hop::{RouteStep, step_at};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) at: usize,
    pub(crate) id: i32,
}

#[derive(Clone, Copy, Debug)]
struct Row {
    at: u16,
    id: u16,
}

#[derive(Clone, Debug)]
pub(crate) struct Stops {
    configuration: Vec<Vec<Row>>,
    game: Vec<Vec<Row>>,
}

impl Stops {
    pub(crate) fn new(steps: &[RouteStep], direction: Direction) -> Option<Self> {
        let rows = |phase, state| rows(steps, direction, phase, state);
        Some(Self {
            configuration: rows(Phase::Configuration, ConnectionState::Configuration)?,
            game: rows(Phase::Game, ConnectionState::Game)?,
        })
    }

    #[inline]
    pub(crate) fn next(&self, phase: Phase, at: usize, id: i32) -> Stop {
        let positions = match phase {
            Phase::Login => return Stop { at, id },
            Phase::Configuration => &self.configuration,
            Phase::Game => &self.game,
        };
        let row = usize::try_from(id)
            .ok()
            .and_then(|id| positions.get(at)?.get(id));
        row.map_or(Stop { at, id }, |row| Stop {
            at: usize::from(row.at),
            id: i32::from(row.id),
        })
    }
}

fn rows(
    steps: &[RouteStep],
    direction: Direction,
    phase: Phase,
    state: ConnectionState,
) -> Option<Vec<Vec<Row>>> {
    let mut positions = vec![Vec::new(); steps.len()];
    for at in (0..steps.len()).rev() {
        let RouteStep { rules, hop } = step_at(steps, direction, at)?;
        let (from, side, plan) = match direction {
            Direction::Down => (hop.newer, PacketSide::Clientbound, hop.plans.down(phase)),
            Direction::Up => (hop.older, PacketSide::Serverbound, hop.plans.up(phase)),
        };
        let later: Option<&Vec<Row>> = positions.get(at.checked_add(1)?);
        let ids = from.domain_len(Domain::Packets(state, side))?;
        let row = |id: u32| {
            let source = i32::try_from(id).ok()?;
            let target = renumber(plan, source).ok();
            let passed = target.filter(|_| !(rules.stops)(hop, direction, phase, source));
            let Some(target) = passed else {
                return Some(Row {
                    at: u16::try_from(at).ok()?,
                    id: u16::try_from(id).ok()?,
                });
            };
            match later {
                Some(later) => later.get(usize::try_from(target).ok()?).copied(),
                None => Some(Row {
                    at: u16::try_from(steps.len()).ok()?,
                    id: u16::try_from(target).ok()?,
                }),
            }
        };
        let filled = (0..ids).map(row).collect::<Option<Vec<_>>>()?;
        *positions.get_mut(at)? = filled;
    }
    Some(positions)
}
