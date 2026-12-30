use bevy_ecs::entity::Entity;
use mcrs_minecraft_inventory_player::MAIN;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_inventory_server::MenuSlots;

pub(crate) fn unshown_entries<'menu>(
    viewer: Entity,
    first: MenuSlots<'menu>,
    open: MenuSlots<'menu>,
) -> impl Iterator<Item = u16> + 'menu {
    (0..first.layout.len()).filter(move |&entry| {
        first.slot(entry).is_some_and(|slot| {
            slot.holder == viewer
                && (MAIN.contains(&slot.index) || slot.index == OFF_HAND)
                && open.entries_of(slot).next().is_none()
        })
    })
}
