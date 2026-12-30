use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{Dying, Revived};
use mcrs_minecraft_mob_effect::ActiveEffects;

use crate::apply_effect_edit::remove_empty_effects;

pub(crate) fn clear_removed_player_effects(
    players: Query<(Entity, &Dying), (With<Player>, With<ActiveEffects>, Changed<Dying>)>,
    mut commands: Commands,
) {
    for (player, dying) in &players {
        if dying.state().corpse_removed() {
            commands.entity(player).try_remove::<ActiveEffects>();
        }
    }
}

pub(crate) fn clear_revived_effects(
    revived: On<Revived>,
    mut players: Query<&mut ActiveEffects>,
    mut commands: Commands,
) {
    if let Ok(mut effects) = players.get_mut(revived.player) {
        *effects = ActiveEffects::default();
        remove_empty_effects(&mut commands, revived.player);
    }
}
