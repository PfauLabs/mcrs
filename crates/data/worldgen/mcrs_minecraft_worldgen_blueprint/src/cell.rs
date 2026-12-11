use mcrs_minecraft_core::{Axis, Direction};
use mcrs_minecraft_worldgen_feature::template::PaletteState;

use crate::rules::{self, BlueprintError, state};
use crate::turn::{Turn, turned};

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Exact(PaletteState),
    Settled(PaletteState),
    Ground,
    Void,
    Invalid(BlueprintError),
}

pub const GROUND: Cell = Cell::Ground;
pub const VOID: Cell = Cell::Void;

fn cell(state: Result<PaletteState, BlueprintError>, wrap: fn(PaletteState) -> Cell) -> Cell {
    state.map_or_else(Cell::Invalid, wrap)
}

pub fn block(state_text: &str) -> Cell {
    cell(state(state_text), Cell::Exact)
}

pub fn settled(state_text: &str) -> Cell {
    cell(state(state_text), Cell::Settled)
}

pub fn stairs(block: &str, facing: Direction) -> Cell {
    cell(rules::stairs(block, facing), Cell::Settled)
}

pub fn log(block: &str, axis: Axis) -> Cell {
    cell(
        state(block).map(|state| rules::with(&state, "axis", axis.name())),
        Cell::Exact,
    )
}

impl Cell {
    pub fn turned(&self, turn: Turn) -> Cell {
        match self {
            Cell::Exact(state) => Cell::Exact(turned(state, turn)),
            Cell::Settled(state) => Cell::Settled(turned(state, turn)),
            other => other.clone(),
        }
    }
}
