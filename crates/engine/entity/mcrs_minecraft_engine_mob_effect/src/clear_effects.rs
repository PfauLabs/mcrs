use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{Dying, Health, RespawnRequest};
use mcrs_minecraft_mob_effect::ActiveEffects;

pub(crate) fn clear_removed_player_effects(
    players: Query<(Entity, &Dying), (With<Player>, With<ActiveEffects>, Changed<Dying>)>,
    mut commands: Commands,
) {
    for (player, dying) in &players {
        if dying.state().corpse_removed() {
            commands.entity(player).remove::<ActiveEffects>();
        }
    }
}

pub(crate) fn clear_respawned_player_effects(
    mut requests: MessageReader<RespawnRequest>,
    players: Query<&Health, (With<Player>, With<ActiveEffects>)>,
    mut commands: Commands,
) {
    for request in requests.read() {
        if players
            .get(request.player)
            .is_ok_and(|health| !health.has_health())
        {
            commands.entity(request.player).remove::<ActiveEffects>();
        }
    }
}
