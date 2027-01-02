use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_inventory_menu::{MenuClosed, MenuOpened, Menus};
use mcrs_minecraft_inventory_drag::Drag;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(storage = "SparseSet")]
pub(crate) struct MenuDrag(pub(crate) Drag);

pub(crate) fn start_drags(opened: On<MenuOpened>, mut commands: Commands) {
    commands.entity(opened.menu).try_insert(MenuDrag::default());
}

pub(crate) fn end_drags(
    closed: On<MenuClosed>,
    viewers: Query<&Menus>,
    mut drags: Query<&mut MenuDrag>,
) {
    let Ok(menus) = viewers.get(closed.viewer) else {
        return;
    };
    for menu in menus.iter() {
        if let Ok(mut drag) = drags.get_mut(menu) {
            drag.set_if_neq(MenuDrag::default());
        }
    }
}
