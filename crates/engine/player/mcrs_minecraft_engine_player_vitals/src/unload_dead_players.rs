use bevy_ecs::message::MessageReader;
use bevy_ecs::query::{With, Without};
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::UnloadedClient;

pub(crate) fn unload_dead_players(
    mut deaths: MessageReader<Died>,
    players: Query<(), (With<Player>, Without<UnloadedClient>)>,
    mut commands: Commands,
) {
    for death in deaths.read() {
        if players.contains(death.target) {
            commands
                .entity(death.target)
                .insert(UnloadedClient::default());
        }
    }
}
