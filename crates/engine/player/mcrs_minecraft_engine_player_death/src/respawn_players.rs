use alloc::vec::Vec;
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Ref};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::query::{Has, With};
use bevy_ecs::system::{Commands, Local, Query, Res};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_damage::{Health, HealthRequest, RespawnRequest};
use mcrs_minecraft_engine_dimension::DimensionLabel;
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_entity::{ChangeDimensionRequest, Player};
use mcrs_minecraft_engine_player::HiddenPlayer;
use mcrs_minecraft_engine_player_flow::max_health;
use mcrs_minecraft_engine_player_state::{
    Arrival, KeptPlayerData, PlayerFileState, PlayerRequest, PlayerSprinting, ShiftKey,
    UnloadedClient, respawn_packet,
};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundGameEvent;

use crate::send_health::SentHealth;

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub(crate) struct HiddenForRespawn;

#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct RespawnedInPlace(PlayerSession);

type RespawnedPlayer<'a> = (
    &'a Health,
    &'a mut PlayerFileState,
    &'a PlayerGameMode,
    &'a Owner,
    Option<&'a AttributeInstances>,
    Option<&'a mut UnloadedClient>,
    Option<Ref<'a, PlayerSprinting>>,
    Option<&'a mut ShiftKey>,
    Has<HiddenPlayer>,
);

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::marker_toggle,
        reason = "the marker flips only once per death and once per respawn, and the player tile publisher filters on it"
    )
)]
pub(crate) fn respawn_players(
    mut requests: MessageReader<RespawnRequest>,
    mut players: Query<RespawnedPlayer, With<Player>>,
    own: Option<Res<DimensionLabel>>,
    running: Option<Res<RunningDimensions>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut changes: MessageWriter<ChangeDimensionRequest>,
    mut health: MessageWriter<HealthRequest>,
    mut placements: MessageWriter<PlayerRequest>,
    mut respawned_in_place: MessageWriter<RespawnedInPlace>,
    mut commands: Commands,
    mut batch: Local<Vec<RespawnRequest>>,
) {
    batch.clear();
    batch.extend(requests.read().copied());
    batch.sort_by_key(|request| request.player);
    let mut respawned = None;
    for request in batch.iter() {
        let Ok((
            current,
            mut file_state,
            game_mode,
            &Owner(session),
            attributes,
            unloaded,
            sprinting,
            shift,
            hidden,
        )) = players.get_mut(request.player)
        else {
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
                player = ?request.player,
                dimension = ?request.dimension,
                "a player does not respawn in a dimension that does not run"
            );
            continue;
        };
        if respawned == Some(request.player) {
            continue;
        }
        respawned = Some(request.player);
        health.write(HealthRequest::reset(request.player, max_health(attributes)));
        reset_file_state(&mut file_state);
        if let Some(sprinting) = sprinting {
            placements.write(PlayerRequest::stop_sprint(
                request.player,
                sprinting.last_changed(),
            ));
        }
        if let Some(mut shift) = shift {
            shift.set_if_neq(ShiftKey(false));
        }
        match unloaded {
            Some(mut unloaded) => {
                unloaded.set_if_neq(UnloadedClient::default());
            }
            None => {
                commands
                    .entity(request.player)
                    .insert(UnloadedClient::default());
            }
        }
        if own.as_deref().map(|own| own.0) != Some(request.dimension) {
            changes.write(ChangeDimensionRequest {
                player: request.player,
                to: dimension.key.clone(),
                transform: request.transform,
            });
            continue;
        }
        packets.write(mcrs_minecraft_engine_bus::to(
            session,
            respawn_packet(
                dimension.dimension_type,
                dimension.key.clone(),
                game_mode.0,
                KeptPlayerData::Nothing,
            ),
        ));
        placements.write(PlayerRequest::place(
            request.player,
            Arrival::absolute(request.transform),
        ));
        respawned_in_place.write(RespawnedInPlace(session));
        let mut player = commands.entity(request.player);
        player.remove::<SentHealth>();
        if hidden {
            player.remove::<HiddenPlayer>();
        } else {
            player.insert((HiddenPlayer, HiddenForRespawn));
        }
    }
}

pub(crate) fn start_level_load(
    mut respawned: MessageReader<RespawnedInPlace>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    packets.write_batch(respawned.read().map(|&RespawnedInPlace(session)| {
        mcrs_minecraft_engine_bus::to(
            session,
            PacketPayload::GameEvent(ClientboundGameEvent {
                game_event: GameEventKind::LevelChunksLoadStart,
            }),
        )
    }));
}

fn reset_file_state(state: &mut PlayerFileState) {
    let fresh = PlayerFileState::default();
    state.food_level = fresh.food_level;
    state.food_saturation_level = fresh.food_saturation_level;
    state.food_exhaustion_level = fresh.food_exhaustion_level;
    state.fire = fresh.fire;
    state.ticks_frozen = fresh.ticks_frozen;
    state.air = fresh.air;
    state.fall_distance = fresh.fall_distance;
    state.portal_cooldown = fresh.portal_cooldown;
}

pub(crate) fn show_respawned_players(
    players: Query<Entity, With<HiddenForRespawn>>,
    mut commands: Commands,
) {
    for player in &players {
        commands
            .entity(player)
            .remove::<(HiddenPlayer, HiddenForRespawn)>();
    }
}
