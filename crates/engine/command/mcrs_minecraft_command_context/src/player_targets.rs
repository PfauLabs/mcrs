use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::{IntoText, Text};
use rustc_hash::FxHashMap;

#[derive(Clone, Debug)]
pub struct PlayerEntry {
    pub session: PlayerSession,
    pub dimension: usize,
    pub entity: Option<Entity>,
    pub uuid: Uuid,
    pub name: String,
    pub transform: Transform,
    pub mode: GameMode,
    pub dimensions: Dimensions,
    pub has_health: bool,
}

impl PlayerEntry {
    #[must_use]
    pub fn display_name(&self) -> Text {
        self.name
            .clone()
            .into_text()
            .on_click_suggest_command(format!("/tell {} ", self.name))
            .insertion(self.name.clone())
            .on_hover_show_entity(
                ResourceLocationBuf::from(EntityType::Player.location()),
                self.uuid,
                Some(self.name.clone().into_text()),
            )
    }
}

#[derive(Debug, Default)]
pub struct PlayerTargets {
    entries: Vec<PlayerEntry>,
    by_session: FxHashMap<PlayerSession, usize>,
}

impl PlayerTargets {
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &PlayerEntry> + Clone {
        self.entries.iter()
    }

    pub fn get(&self, session: PlayerSession) -> Option<&PlayerEntry> {
        self.entries.get(*self.by_session.get(&session)?)
    }

    pub fn get_mut(&mut self, session: PlayerSession) -> Option<&mut PlayerEntry> {
        self.entries.get_mut(*self.by_session.get(&session)?)
    }

    pub fn named(&self, name: &str) -> Option<&PlayerEntry> {
        self.entries
            .iter()
            .find(|player| player.name == name)
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|player| player.name.eq_ignore_ascii_case(name))
            })
    }

    pub fn rebuild(&mut self, entries: impl IntoIterator<Item = PlayerEntry>) {
        self.entries.clear();
        self.entries.extend(entries);
        self.entries.sort_unstable_by_key(|player| player.session.0);
        self.by_session.clear();
        self.by_session.extend(
            self.entries
                .iter()
                .enumerate()
                .map(|(index, player)| (player.session, index)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use mcrs_minecraft_engine_entity::Transform;
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_pose::Dimensions;
    use mcrs_minecraft_protocol::uuid::Uuid;

    fn player(session: u64, dimension: usize, entity: Option<u32>) -> PlayerEntry {
        PlayerEntry {
            session: PlayerSession(session),
            dimension,
            entity: entity.map(|raw| Entity::from_raw_u32(raw).unwrap()),
            uuid: Uuid::from_u128(u128::from(session)),
            name: format!("player{session}"),
            transform: Transform::IDENTITY,
            mode: GameMode::Survival,
            dimensions: Dimensions::scalable(0.6, 1.8),
            has_health: true,
        }
    }

    #[test]
    fn rebuild_orders_players_by_session_and_keeps_each_entry() {
        let mut players = PlayerTargets::default();
        players.rebuild([
            player(3, 1, Some(30)),
            player(1, 0, None),
            player(2, 1, Some(20)),
        ]);
        let sessions: Vec<u64> = players.iter().map(|p| p.session.0).collect();
        assert_eq!(sessions, [1, 2, 3]);
        let expected = [(1, 0, None), (2, 1, Some(20)), (3, 1, Some(30))];
        for (session, dimension, entity) in expected {
            let entry = players.get(PlayerSession(session)).unwrap();
            assert_eq!(entry.dimension, dimension);
            assert_eq!(entry.entity.map(Entity::index_u32), entity);
        }
    }
}
