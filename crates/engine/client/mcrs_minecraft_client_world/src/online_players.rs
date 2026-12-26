use bevy::prelude::*;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerInfoRemove, ClientboundPlayerInfoUpdate,
};

#[derive(Clone, Debug)]
pub struct OnlinePlayer {
    pub uuid: Uuid,
    pub name: String,
    pub game_mode: GameMode,
}

#[derive(Resource, Default, Debug)]
pub struct OnlinePlayers(pub Vec<OnlinePlayer>);

impl OnlinePlayers {
    pub(crate) fn is_spectator(&self, uuid: Uuid) -> bool {
        self.0
            .iter()
            .any(|player| player.uuid == uuid && player.game_mode == GameMode::Spectator)
    }
}

pub(crate) fn clear_online_players(mut players: ResMut<OnlinePlayers>) {
    players.0.clear();
}

pub(crate) fn on_player_info_update(
    event: On<Received<ClientboundPlayerInfoUpdate<'static>>>,
    mut players: ResMut<OnlinePlayers>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    for entry in packet.entries.iter() {
        let known = players
            .0
            .iter()
            .position(|player| player.uuid == entry.player_uuid);
        let game_mode = packet.actions.update_game_mode().then_some(entry.game_mode);
        if packet.actions.add_player() {
            let previous = known.map(|at| players.0.remove(at));
            players.0.push(OnlinePlayer {
                uuid: entry.player_uuid,
                name: entry.username.to_string(),
                game_mode: game_mode
                    .or(previous.map(|player| player.game_mode))
                    .unwrap_or_default(),
            });
        } else if let Some(game_mode) = game_mode
            && let Some(player) = known.and_then(|at| players.0.get_mut(at))
        {
            player.game_mode = game_mode;
        }
    }
}

pub(crate) fn on_player_info_remove(
    event: On<Received<ClientboundPlayerInfoRemove>>,
    mut players: ResMut<OnlinePlayers>,
) {
    if let Some(packet) = event.packet() {
        players
            .0
            .retain(|player| !packet.players.contains(&player.uuid));
    }
}
