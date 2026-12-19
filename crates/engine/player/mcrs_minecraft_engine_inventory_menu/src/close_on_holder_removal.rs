use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_slots::Slots;

use crate::HolderMenus;
use crate::MenuCommandsExt;
use crate::MenuOf;
use crate::Menus;

pub(crate) fn close_on_holder_removal(
    removed: On<Remove<Slots>>,
    index: Res<HolderMenus>,
    menus: Query<&MenuOf>,
    viewers: Query<&Menus>,
    mut commands: Commands,
) {
    let holder = removed.event().entity;
    for &menu in index.menus_of(holder) {
        let Ok(&MenuOf(viewer)) = menus.get(menu) else {
            continue;
        };
        if viewer == holder {
            continue;
        }
        let Ok(viewer_menus) = viewers.get(viewer) else {
            continue;
        };
        if viewer_menus.open() == Some(menu) && viewer_menus.first() != Some(menu) {
            commands.entity(viewer).close_menu();
        }
    }
}
