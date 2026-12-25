use std::collections::BTreeMap;

use bevy_ecs::resource::Resource;
use mcrs_engine_cell::CellId;

use mcrs_minecraft_engine_channel::{OnlinePlayers, RosterRow};
use rustc_hash::FxHashMap;

use crate::own_players::OwnRow;

#[derive(Resource, Default)]
pub struct PlayerRoster(BTreeMap<CellId, CellPlayers>);

pub(crate) struct CellPlayers {
    pub(crate) rows: Vec<OwnRow>,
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

    pub(crate) fn wants_others(&self, cell: CellId) -> bool {
        self.0
            .get(&cell)
            .is_some_and(|players| players.wants_others)
    }

    pub(crate) fn others(&self, cell: CellId, online: &OnlinePlayers) -> Vec<RosterRow> {
        let mut others = self
            .0
            .iter()
            .filter(|(reported, _)| **reported != cell)
            .flat_map(|(_, players)| &players.rows)
            .peekable();
        if others.peek().is_none() {
            return Vec::new();
        }
        let names: FxHashMap<_, _> = online
            .iter()
            .map(|(uuid, player)| (player.session, (uuid, &player.name)))
            .collect();
        others
            .filter_map(|row| {
                let &(uuid, name) = names.get(&row.session)?;
                Some(RosterRow {
                    dim: row.dim,
                    session: row.session,
                    uuid,
                    name: name.clone(),
                    transform: row.transform,
                    mode: row.mode,
                    dimensions: row.dimensions,
                    has_health: row.has_health,
                })
            })
            .collect()
    }
}
