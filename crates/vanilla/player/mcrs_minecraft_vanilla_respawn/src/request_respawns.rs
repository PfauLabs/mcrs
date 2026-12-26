use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query};
use mcrs_minecraft_engine_damage::{Health, RespawnRequest};
use mcrs_minecraft_engine_entity::Player;

use crate::respawn_command::RespawnCommand;
use crate::spawn_site::{SpawnSearch, SpawnSite};
use mcrs_minecraft_engine_player_flow::PendingSpawnSearch;

pub(crate) fn request_respawns(
    mut commands: MessageReader<RespawnCommand>,
    players: Query<&Health, With<Player>>,
    site: SpawnSite,
    mut requests: MessageWriter<RespawnRequest>,
    mut placements: Commands,
    mut requested: Local<Vec<Entity>>,
) {
    requested.clear();
    for command in commands.read() {
        if requested.contains(&command.player) {
            continue;
        }
        let Ok(health) = players.get(command.player) else {
            continue;
        };
        if health.has_health() {
            continue;
        }
        let Some(respawn) = site.world_spawn() else {
            tracing::error!(
                player = ?command.player,
                "a dead player does not respawn: no dimension of the world spawn runs"
            );
            continue;
        };
        if respawn.search == SpawnSearch::InTarget {
            placements
                .entity(command.player)
                .try_insert(PendingSpawnSearch);
        }
        requested.push(command.player);
        requests.write(RespawnRequest {
            player: command.player,
            dimension: respawn.dimension,
            transform: respawn.transform,
        });
    }
}
