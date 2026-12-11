use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_inventory_menu::MenuClosed;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_item_commit::InventoryRequests;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_item_request::RequestPurpose;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_player_holders::PlayerHolders;

use crate::close_inventory_menu::Carried;
use crate::close_inventory_menu::CloseMove;
use crate::close_inventory_menu::Destination;
use crate::close_inventory_menu::close_inventory_menu;
use crate::close_place::close_place;
use crate::close_scope::CloseScope;
use crate::from_holders::from_holders;

pub(crate) fn close_menu_moves(
    closed: On<MenuClosed>,
    menus: Query<&Menus>,
    mut commands: Commands,
) {
    let MenuClosed { viewer, menu } = *closed;
    let Ok(menus) = menus.get(viewer) else {
        return;
    };
    let scope = if menus.iter().next() == Some(menu) {
        CloseScope::InventoryMenu
    } else {
        CloseScope::OtherMenu
    };
    commands.run_system_cached_with(apply_close, (viewer, scope));
}

fn apply_close(
    In((player, scope)): In<(Entity, CloseScope)>,
    world: &World,
    players: Query<(&Slots, &Selected, &PlayerHolders)>,
    holder_slots: Query<&Slots>,
    mut stacks: Stacks,
    table: Res<ItemTable>,
    mut commands: Commands,
) {
    let Some(requests) = world.get_resource::<InventoryRequests>() else {
        return;
    };
    let Ok((inventory, selected, holders)) = players.get(player) else {
        return;
    };
    let mut values = from_holders(
        inventory,
        selected.0,
        Some(holders),
        |holder| holder_slots.get(holder).ok(),
        |stack| stacks.to_value(stack),
    );
    if scope == CloseScope::OtherMenu {
        values.craft_grid = Default::default();
    }
    if !values.has_carried() {
        return;
    }
    let mut request = Request::close(RequestId {
        source: requests.source,
        serial: RequestPurpose::Close.serial(),
    });
    let place = |from, index| close_place(world, player, *holders, from, index);
    for CloseMove { from, to, count } in close_inventory_menu(&values, &table, place) {
        let from = match from {
            Carried::Cursor => SlotRef {
                holder: holders.cursor,
                index: 0,
            },
            Carried::CraftGrid(index) => SlotRef {
                holder: holders.craft_grid,
                index,
            },
        };
        request = match to {
            Destination::Inventory(index) => {
                let to = SlotRef {
                    holder: player,
                    index,
                };
                request.with(Op::Split { from, to, count })
            }
            Destination::Drop => request.with(Op::Drop { from, count }),
        };
    }
    commands.entity(player).request(request);
}
