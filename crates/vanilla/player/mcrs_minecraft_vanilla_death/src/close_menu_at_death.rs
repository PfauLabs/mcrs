use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Died;
use mcrs_minecraft_engine_inventory_menu::MenuCommandsExt;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_player_holders::PlayerHolders;

use crate::drop_held_stacks::drop_held;

pub(crate) fn close_menu_at_death(
    mut deaths: MessageReader<Died>,
    players: Query<
        (
            &Menus,
            &PlayerHolders,
            &Transform,
            PlayerShape,
            Option<&EntityUuid>,
        ),
        With<Player>,
    >,
    holder_slots: Query<&Slots>,
    mut commands: Commands,
) {
    for death in deaths.read() {
        let Ok((menus, holders, transform, shape, uuid)) = players.get(death.target) else {
            continue;
        };
        if menus.open() == menus.first() {
            continue;
        }
        drop_held(
            &[holders.cursor],
            transform,
            &shape,
            uuid,
            &holder_slots,
            commands.reborrow(),
        );
        commands.entity(death.target).close_menu();
    }
}
