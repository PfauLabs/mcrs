use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Ref};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::{Has, With};
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_damage::max_health;
use mcrs_minecraft_engine_damage::{Health, HealthRequest, RespawnRequest};
use mcrs_minecraft_engine_dimension::{DimensionLabel, GameRules, RunningDimensions};
use mcrs_minecraft_engine_entity::{ChangeDimensionRequest, DimensionChangeCause, Player};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player::HiddenPlayer;
use mcrs_minecraft_engine_player_flow::EnterLevel;
use mcrs_minecraft_engine_player_state::{
    Arrival, PlayerFileState, PlayerRequest, PlayerSprinting, SentAbilities, ShiftKey,
    UnloadedClient,
};
use mcrs_minecraft_engine_shared::PlayerFlying;
use mcrs_minecraft_game_mode::{AbilitySpeeds, GameMode, PlayerGameMode};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerAbilities;

use crate::send_health::SentHealth;

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub(crate) struct HiddenForRespawn;

type RespawnedPlayer<'a> = (
    &'a Health,
    &'a mut PlayerFileState,
    &'a PlayerGameMode,
    &'a mut AbilitySpeeds,
    &'a mut SentAbilities,
    &'a mut PlayerFlying,
    &'a Attributes,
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
    mut entries: MessageWriter<EnterLevel>,
    rules: Option<Res<GameRules>>,
    mut changes: MessageWriter<ChangeDimensionRequest>,
    mut health: MessageWriter<HealthRequest>,
    mut placements: MessageWriter<PlayerRequest>,
    mut commands: Commands,
) {
    for request in requests.read() {
        let player = request.player;
        let Ok((
            current,
            mut file_state,
            game_mode,
            mut speeds,
            mut sent_abilities,
            mut flying,
            attributes,
            unloaded,
            sprinting,
            shift,
            hidden,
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
        let keep_experience = rules
            .as_deref()
            .is_some_and(|rules| rules.is_on(GameRule::KeepInventory))
            || game_mode.0 == GameMode::Spectator;
        reset_file_state(&mut file_state, keep_experience);
        speeds.set_if_neq(AbilitySpeeds::default());
        flying.set_if_neq(PlayerFlying(game_mode.always_flies()));
        let abilities = ClientboundPlayerAbilities::new(game_mode.0, *speeds, flying.0);
        sent_abilities.set_if_neq(SentAbilities::from(&abilities));
        if let Some(sprinting) = sprinting.filter(|sprinting| sprinting.is_sprinting()) {
            placements.write(PlayerRequest::stop_sprint(player, sprinting.last_changed()));
        }
        if let Some(mut shift) = shift {
            shift.set_if_neq(ShiftKey(false));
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
        let mut player = commands.entity(player);
        player.remove::<SentHealth>();
        if hidden {
            player.remove::<HiddenPlayer>();
        } else {
            player.insert((HiddenPlayer, HiddenForRespawn));
        }
    }
}

fn reset_file_state(state: &mut PlayerFileState, keep_experience: bool) {
    let fresh = PlayerFileState::default();
    state.food_level = fresh.food_level;
    state.food_saturation_level = fresh.food_saturation_level;
    state.food_exhaustion_level = fresh.food_exhaustion_level;
    state.fire = fresh.fire;
    state.ticks_frozen = fresh.ticks_frozen;
    state.fall_distance = fresh.fall_distance;
    state.portal_cooldown = fresh.portal_cooldown;
    if !keep_experience {
        state.xp_level = fresh.xp_level;
        state.xp_total = fresh.xp_total;
        state.xp_progress = fresh.xp_progress;
        state.score = fresh.score;
    }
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
