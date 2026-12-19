use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_slot_gate::GateQuery;
use mcrs_minecraft_engine_slot_gate::SlotPolicy;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_transaction::Filter;
use mcrs_minecraft_player_holders::PlayerHolders;

use crate::close_inventory_menu::Carried;
use crate::insert_stack::Place;

pub fn close_place(
    world: &World,
    player: Entity,
    holders: PlayerHolders,
    from: Carried,
    index: u16,
) -> Place {
    let (holder, source) = match from {
        Carried::Cursor => (holders.cursor, 0),
        Carried::CraftGrid(source) => (holders.craft_grid, source),
    };
    let stack = world
        .get::<Slots>(holder)
        .and_then(|slots| slots.get(usize::from(source)));
    stack.map_or(Place::OPEN, |stack| slot_place(world, player, stack, index))
}

pub(crate) fn slot_place(world: &World, player: Entity, stack: Entity, index: u16) -> Place {
    let Some(policy) = world.get::<SlotPolicy>(player) else {
        return Place::OPEN;
    };
    let query = GateQuery {
        slot: SlotRef {
            holder: player,
            index,
        },
        actor: player,
        stack,
    };
    let access = policy.access(index);
    match access.place.answer(world, &query) {
        Filter::Permits => Place::Permits {
            limit: access.limit,
        },
        Filter::Refuses => Place::Refuses,
    }
}
