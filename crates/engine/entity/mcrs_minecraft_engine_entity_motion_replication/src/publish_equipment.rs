use bevy_app::{App, FixedPostUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::query::{Or, With};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::{EquipmentLook, SlotLook};
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_player::Replicated;
use mcrs_minecraft_engine_shared::PlayerTiles;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack_wire::{WireError, WireStack};
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_protocol::frame::MAX_FRAME_BODY;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_replication::SeenStacks;

use crate::PublishedTile;

const MAX_SEEN_STACK: usize = MAX_FRAME_BODY / (2 * EquipmentSlot::ALL.len());

#[derive(Debug, Default)]
pub struct EquipmentReplicationPlugin;

impl Plugin for EquipmentReplicationPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimEquipmentReplicationPlugin);
    }
}

#[derive(Clone, Copy, Debug)]
struct DimEquipmentReplicationPlugin;

impl Plugin for DimEquipmentReplicationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EquipmentChanges>()
            .init_resource::<TileEvents>()
            .add_observer(note_change)
            .add_observer(note_removal)
            .add_observer(note_arrival)
            .add_systems(
                FixedPostUpdate,
                publish_equipment
                    .run_if(equipment_changed)
                    .after(PlayerTiles),
            );
    }
}

#[derive(Resource, Debug, Default)]
struct EquipmentChanges(Vec<Entity>);

fn note_change(
    insert: On<Insert<(Equipment, EquipmentLook)>>,
    mut changes: ResMut<EquipmentChanges>,
) {
    changes.0.push(insert.event().entity);
}

fn note_removal(
    remove: On<Remove<(Equipment, EquipmentLook)>>,
    mut changes: ResMut<EquipmentChanges>,
) {
    changes.0.push(remove.event().entity);
}

fn note_arrival(
    add: On<Add<(MotionId, Replicated)>>,
    equipped: Query<(), Or<(With<Equipment>, With<EquipmentLook>)>>,
    mut changes: ResMut<EquipmentChanges>,
) {
    if equipped.contains(add.event().entity) {
        changes.0.push(add.event().entity);
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn equipment_changed(changes: Res<EquipmentChanges>) -> bool {
    !changes.0.is_empty()
}

fn publish_equipment(
    mut changes: ResMut<EquipmentChanges>,
    subjects: Query<(
        Option<&Replicated>,
        Option<(&MotionId, &PublishedTile)>,
        Option<&Equipment>,
        Option<&EquipmentLook>,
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
        let Ok((player, body, worn, look)) = subjects.get(entity) else {
            continue;
        };
        let subject = match (player, body) {
            (Some(player), _) => Some((player.tile, player.id)),
            (None, Some((id, published))) => published.tile().map(|tile| (tile, id.0)),
            (None, None) => None,
        };
        if let Some((tile, id)) = subject {
            let stacks = seen_stacks(worn, look, &names);
            events.push(tile, id, EntityEvent::Data(stacks.into()));
        }
    }
}

fn seen_stacks(
    worn: Option<&Equipment>,
    look: Option<&EquipmentLook>,
    names: &RegistryNames<'_>,
) -> SeenStacks {
    EquipmentSlot::ALL
        .into_iter()
        .filter_map(|slot| {
            let seen = match look.and_then(|look| look.get(slot)) {
                Some(SlotLook::Empty) => return None,
                Some(SlotLook::Stack(stack)) => stack,
                None => worn?.get(slot)?,
            };
            match bounded(seen, names) {
                Ok(stack) => Some((slot, stack)),
                Err(error) => {
                    tracing::warn!(
                        slot = slot.name(),
                        "a stack of the equipment has no wire form: {error:?}"
                    );
                    None
                }
            }
        })
        .collect()
}

fn bounded(stack: &ItemTemplate, names: &RegistryNames<'_>) -> Result<WireStack, WireError> {
    let wire = WireStack::write(Some(stack), names)?;
    let size = wire.bytes().len();
    if size <= MAX_SEEN_STACK {
        return Ok(wire);
    }
    tracing::warn!(
        size,
        "a stack of the equipment is over {MAX_SEEN_STACK} bytes, so its viewers see it without components"
    );
    WireStack::write(Some(&ItemTemplate::new(stack.kind, stack.count)), names)
}
