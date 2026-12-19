use bevy_ecs::observer::On;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_inventory_menu::MenuOpenCheck;

pub(crate) fn refuse_menu_of_dead(mut check: On<MenuOpenCheck>, viewers: Query<&Health>) {
    if viewers
        .get(check.viewer)
        .is_ok_and(|health| !health.has_health())
    {
        check.refuse();
    }
}
