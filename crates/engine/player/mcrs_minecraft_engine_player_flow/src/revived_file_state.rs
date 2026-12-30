use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::observer::On;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_health::LifeReset;
use mcrs_minecraft_engine_player_state::{PlayerFood, PortalCooldown};
use mcrs_minecraft_entity_value::FrozenTicks;
use mcrs_minecraft_environment_damage::FireTicks;

pub(crate) fn reset_file_state(
    reset: On<LifeReset>,
    mut players: Query<(
        &mut PlayerFood,
        &mut FireTicks,
        &mut FrozenTicks,
        &mut PortalCooldown,
    )>,
) {
    if let Ok((mut food, mut fire, mut frozen, mut portal_cooldown)) = players.get_mut(reset.player)
    {
        food.set_if_neq(PlayerFood::default());
        fire.set_if_neq(FireTicks::default());
        frozen.set_if_neq(FrozenTicks::default());
        portal_cooldown.set_if_neq(PortalCooldown::default());
    }
}
