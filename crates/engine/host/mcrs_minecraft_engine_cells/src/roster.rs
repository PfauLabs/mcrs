use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_channel::{OnlinePlayers, RosterRow};
use rustc_hash::FxHashMap;

use crate::own_players::OwnRow;

#[derive(Resource, Default)]
pub struct PlayerRoster(Vec<(Entity, CellPlayers)>);

pub(crate) struct CellPlayers {
    pub(crate) rows: Vec<OwnRow>,
    pub(crate) wants_others: bool,
}

impl PlayerRoster {
    pub(crate) fn report(&mut self, label: Entity, players: CellPlayers) {
        match self.0.iter_mut().find(|(held, _)| *held == label) {
            Some((_, held)) => *held = players,
            None => self.0.push((label, players)),
        }
    }

    pub(crate) fn forget(&mut self, label: Entity) {
        self.0.retain(|&(held, _)| held != label);
    }

    #[must_use]
    pub fn holds_players(&self) -> bool {
        self.0.iter().any(|(_, players)| !players.rows.is_empty())
    }

    pub(crate) fn wanted_by(&self) -> impl Iterator<Item = Entity> {
        self.0
            .iter()
            .filter(|(_, players)| players.wants_others)
            .map(|&(label, _)| label)
    }

    pub(crate) fn wants_others(&self, label: Entity) -> bool {
        self.0
            .iter()
            .any(|(held, players)| *held == label && players.wants_others)
    }

    pub(crate) fn others(&self, label: Entity, online: &OnlinePlayers) -> Vec<RosterRow> {
        let mut others = self
            .0
            .iter()
            .filter(|(reported, _)| *reported != label)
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
