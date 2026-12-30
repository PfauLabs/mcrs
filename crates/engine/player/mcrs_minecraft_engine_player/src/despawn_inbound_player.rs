use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Commands, Query, Res, With};
use bevy_ecs::world::World;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_flow::{Leaver, despawn_leavers};
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::InboundPlayerDespawn;

pub fn despawn_inbound_player(
    mut reader: MessageReader<InboundPlayerDespawn>,
    index: Res<DimPlayerIndex>,
    players: Query<Entity, With<Player>>,
    mut commands: Commands,
) {
    let leavers: Vec<Leaver> = reader
        .read()
        .map(|&InboundPlayerDespawn { session }| Leaver {
            session,
            player: (index.0.get(&session)).and_then(|&player| players.get(player).ok()),
        })
        .collect();
    commands.queue(move |world: &mut World| despawn_leavers(world, &leavers));
}
