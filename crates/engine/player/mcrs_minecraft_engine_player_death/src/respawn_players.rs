use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_engine_dimension::DimensionLabel;
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{Dying, Health, LifeReset, RespawnRequest, Revived};
use mcrs_minecraft_engine_player::PlayerRespawned;
use mcrs_minecraft_engine_player_flow::EnterLevel;
use mcrs_minecraft_engine_player_flow::{ChangeDimensionRequest, DimensionChangeCause};
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;

use crate::send_health::SentHealth;

pub(crate) fn respawn_players(
    mut requests: MessageReader<RespawnRequest>,
    players: Query<(&Health, Option<&Dying>), With<Player>>,
    own: Option<Res<DimensionLabel>>,
    running: Option<Res<RunningDimensions>>,
    mut entries: MessageWriter<EnterLevel>,
    mut changes: MessageWriter<ChangeDimensionRequest>,
    mut respawned: MessageWriter<PlayerRespawned>,
    mut commands: Commands,
) {
    for request in requests.read() {
        let player = request.player;
        let Ok((current, dying)) = players.get(player) else {
            continue;
        };
        if current.has_health() {
            continue;
        }
        let Some(dimension) = running.as_deref().and_then(|running| {
            running
                .iter()
                .find(|found| found.label == request.dimension)
        }) else {
            tracing::error!(
                ?player,
                dimension = ?request.dimension,
                "a player does not respawn in a dimension that does not run"
            );
            continue;
        };
        commands.trigger(LifeReset { player });
        commands.trigger(Revived { player });
        if own.as_deref().map(|own| own.0) != Some(request.dimension) {
            changes.write(ChangeDimensionRequest {
                player,
                to: dimension.key.clone(),
                transform: request.transform,
                cause: DimensionChangeCause::Respawn,
            });
            continue;
        }
        entries.write(EnterLevel {
            player,
            arrival: Arrival {
                kept: KeptPlayerData::new(),
                ..Arrival::absolute(request.transform)
            },
        });
        commands.entity(player).try_remove::<SentHealth>();
        if !dying.is_some_and(|dying| dying.state().corpse_removed()) {
            respawned.write(PlayerRespawned { player });
        }
    }
}
