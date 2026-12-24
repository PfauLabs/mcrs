use std::collections::BTreeMap;

use bevy_ecs::resource::Resource;
use mcrs_engine_cell::CellId;

use mcrs_minecraft_engine_channel::RosterRow;

#[derive(Resource, Default)]
pub struct PlayerRoster(BTreeMap<CellId, CellPlayers>);

pub(crate) struct CellPlayers {
    pub(crate) rows: Vec<RosterRow>,
    pub(crate) wants_others: bool,
}

impl PlayerRoster {
    pub(crate) fn report(&mut self, cell: CellId, players: CellPlayers) {
        self.0.insert(cell, players);
    }

    pub(crate) fn forget(&mut self, cell: CellId) {
        self.0.remove(&cell);
    }

    #[must_use]
    pub fn holds_players(&self) -> bool {
        self.0.values().any(|players| !players.rows.is_empty())
    }

    pub(crate) fn wanted_by(&self) -> impl Iterator<Item = CellId> {
        self.0
            .iter()
            .filter(|(_, players)| players.wants_others)
            .map(|(&cell, _)| cell)
    }

    pub(crate) fn others(&self, cell: CellId) -> Vec<RosterRow> {
        self.0
            .iter()
            .filter(|(reported, _)| **reported != cell)
            .flat_map(|(_, players)| players.rows.iter().cloned())
            .collect()
    }
}
