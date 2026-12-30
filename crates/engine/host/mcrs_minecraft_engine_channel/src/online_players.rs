use alloc::collections::BTreeMap;
use alloc::string::String;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol::uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
pub struct OnlinePlayer {
    pub name: String,
    pub session: PlayerSession,
}

#[derive(Resource, Default)]
pub struct OnlinePlayers(BTreeMap<(String, Uuid), OnlinePlayer>);

impl OnlinePlayers {
    pub fn insert(&mut self, uuid: Uuid, name: String, session: PlayerSession) {
        self.0
            .insert((folded(&name), uuid), OnlinePlayer { name, session });
    }

    pub fn remove(&mut self, uuid: Uuid, name: &str) {
        self.0.remove(&(folded(name), uuid));
    }

    pub fn iter(&self) -> impl Iterator<Item = (Uuid, &OnlinePlayer)> {
        self.0.iter().map(|(&(_, uuid), player)| (uuid, player))
    }
}

fn folded(name: &str) -> String {
    name.chars().flat_map(char::to_lowercase).collect()
}
