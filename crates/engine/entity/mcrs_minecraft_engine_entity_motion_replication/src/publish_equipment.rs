use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_shared::Replicated;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_replication::WornStacks;

use crate::PublishedTile;

#[derive(Resource, Debug, Default)]
pub(crate) struct EquipmentChanges(Vec<Entity>);

pub(crate) fn note_equipment(insert: On<Insert<Equipment>>, mut changes: ResMut<EquipmentChanges>) {
    changes.0.push(insert.entity);
}

pub(crate) fn note_removal(remove: On<Remove<Equipment>>, mut changes: ResMut<EquipmentChanges>) {
    changes.0.push(remove.entity);
}

pub(crate) fn note_arrival(
    add: On<Add<(MotionId, Replicated)>>,
    equipped: Query<(), With<Equipment>>,
    mut changes: ResMut<EquipmentChanges>,
) {
    if equipped.contains(add.event().entity) {
        changes.0.push(add.event().entity);
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn equipment_changed(changes: Res<EquipmentChanges>) -> bool {
    !changes.0.is_empty()
}

pub(crate) fn publish_equipment(
    mut changes: ResMut<EquipmentChanges>,
    subjects: Query<(
        Option<&Replicated>,
        Option<(&MotionId, &PublishedTile)>,
        Option<&Equipment>,
    )>,
    items: Option<Res<ItemTable>>,
    registries: Option<Res<CurrentRegistries>>,
    mut events: ResMut<TileEvents>,
) {
    let changes = &mut changes.0;
    let (Some(items), Some(registries)) = (items, registries) else {
        tracing::warn!("a dimension without an item table sends no equipment");
        changes.clear();
        return;
    };
    let names = RegistryNames::new(&registries, &items);
    changes.sort_unstable();
    changes.dedup();
    for entity in changes.drain(..) {
        let Ok((player, body, equipment)) = subjects.get(entity) else {
            continue;
        };
        let subject = match (player, body) {
            (Some(player), _) => Some((player.tile, player.id)),
            (None, Some((id, published))) => published.tile().map(|tile| (tile, id.0)),
            (None, None) => None,
        };
        if let Some((tile, id)) = subject {
            let stacks = equipment.map_or_else(WornStacks::default, |equipment| {
                worn_stacks(equipment, &names)
            });
            events.push(tile, id, EntityEvent::Data(stacks.into()));
        }
    }
}

fn worn_stacks(equipment: &Equipment, names: &RegistryNames<'_>) -> WornStacks {
    EquipmentSlot::ALL
        .into_iter()
        .filter_map(|slot| {
            let stack = WireStack::write(Some(equipment.get(slot)?), names);
            match stack {
                Ok(stack) => Some((slot, stack)),
                Err(error) => {
                    tracing::warn!(
                        "the stack in the slot {} has no wire form: {error:?}",
                        slot.name()
                    );
                    None
                }
            }
        })
        .collect()
}
