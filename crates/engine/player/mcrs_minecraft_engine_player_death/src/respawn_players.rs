use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Ref};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_damage::{Air, max_health};
use mcrs_minecraft_engine_damage::{Dying, Health, HealthRequest, RespawnRequest};
use mcrs_minecraft_engine_dimension::DimensionLabel;
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_entity::{
    ChangeDimensionRequest, DimensionChangeCause, FallDistance, Player,
};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::PlayerRespawned;
use mcrs_minecraft_engine_player_flow::EnterLevel;
use mcrs_minecraft_engine_player_state::{
    Arrival, PlayerFileState, PlayerRequest, PlayerSprinting, SentAbilities, ShiftKey,
    UnloadedClient,
};
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_game_mode::{AbilitySpeeds, PlayerGameMode};
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerAbilities;

use crate::send_health::SentHealth;

type RespawnedPlayer<'a> = (
    &'a Health,
    &'a mut PlayerFileState,
    Option<&'a mut FallDistance>,
    &'a PlayerGameMode,
    &'a mut AbilitySpeeds,
    &'a mut SentAbilities,
    &'a mut PlayerFlying,
    &'a Attributes,
    Option<&'a mut UnloadedClient>,
    Option<Ref<'a, PlayerSprinting>>,
    Option<&'a ShiftKey>,
    Option<&'a Dying>,
    Option<&'a Air>,
);

pub(crate) fn respawn_players(
    mut requests: MessageReader<RespawnRequest>,
    mut players: Query<RespawnedPlayer, With<Player>>,
    own: Option<Res<DimensionLabel>>,
    running: Option<Res<RunningDimensions>>,
    mut entries: MessageWriter<EnterLevel>,
    mut changes: MessageWriter<ChangeDimensionRequest>,
    mut health: MessageWriter<HealthRequest>,
    mut placements: MessageWriter<PlayerRequest>,
    mut respawned: MessageWriter<PlayerRespawned>,
    mut commands: Commands,
) {
    for request in requests.read() {
        let player = request.player;
        let Ok((
            current,
            mut file_state,
            fall_distance,
            game_mode,
            mut speeds,
            mut sent_abilities,
            mut flying,
            attributes,
            unloaded,
            sprinting,
            shift,
            dying,
            air,
        )) = players.get_mut(player)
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
                ?player,
                dimension = ?request.dimension,
                "a player does not respawn in a dimension that does not run"
            );
            continue;
        };
        health.write(HealthRequest::reset(
            player,
            max_health(attributes.instances()),
        ));
        reset_file_state(&mut file_state);
        if let Some(mut fall_distance) = fall_distance {
            fall_distance.set_if_neq(FallDistance::default());
        }
        speeds.set_if_neq(AbilitySpeeds::default());
        flying.set_if_neq(PlayerFlying(game_mode.always_flies()));
        let abilities = ClientboundPlayerAbilities::new(game_mode.0, *speeds, flying.0);
        sent_abilities.set_if_neq(SentAbilities::from(&abilities));
        if let Some(sprinting) = sprinting.filter(|sprinting| sprinting.is_sprinting()) {
            placements.write(PlayerRequest::stop_sprint(player, sprinting.last_changed()));
        }
        if air.is_some_and(|air| *air != Air::default()) {
            commands.entity(player).insert(Air::default());
        }
        if shift.is_some_and(|shift| shift.0) {
            commands.entity(player).insert(ShiftKey(false));
        }
        match unloaded {
            Some(mut unloaded) => {
                unloaded.set_if_neq(UnloadedClient::default());
            }
            None => {
                commands.entity(player).insert(UnloadedClient::default());
            }
        }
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
        commands.entity(player).remove::<SentHealth>();
        if !dying.is_some_and(|dying| dying.state().corpse_removed()) {
            respawned.write(PlayerRespawned { player });
        }
    }
}

fn reset_file_state(state: &mut PlayerFileState) {
    let fresh = PlayerFileState::default();
    state.food_level = fresh.food_level;
    state.food_saturation_level = fresh.food_saturation_level;
    state.food_exhaustion_level = fresh.food_exhaustion_level;
    state.fire = fresh.fire;
    state.ticks_frozen = fresh.ticks_frozen;
    state.portal_cooldown = fresh.portal_cooldown;
}
