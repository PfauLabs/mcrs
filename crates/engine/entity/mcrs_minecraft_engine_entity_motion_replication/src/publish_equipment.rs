use bevy_app::{App, FixedPostUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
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
use mcrs_minecraft_replication::WornStacks;

use crate::PublishedTile;

const MAX_SEEN_STACK: usize = MAX_FRAME_BODY / (2 * EquipmentSlot::ALL.len());

pub type SeenStack = fn(EquipmentSlot, ItemTemplate) -> Option<ItemTemplate>;

#[derive(Debug)]
pub struct EquipmentReplicationPlugin {
    pub seen_stack: SeenStack,
}

impl Default for EquipmentReplicationPlugin {
    fn default() -> Self {
        Self {
            seen_stack: |_, stack| Some(stack),
        }
    }
}

impl Plugin for EquipmentReplicationPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimEquipmentReplicationPlugin(SeenBy(self.seen_stack)));
    }
}

#[derive(Clone, Copy, Debug)]
struct DimEquipmentReplicationPlugin(SeenBy);

impl Plugin for DimEquipmentReplicationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EquipmentChanges>()
            .init_resource::<TileEvents>()
            .insert_resource(self.0)
            .add_observer(note_equipment)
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

#[derive(Resource, Clone, Copy, Debug)]
struct SeenBy(SeenStack);

#[derive(Resource, Debug, Default)]
struct EquipmentChanges(Vec<Entity>);

fn note_equipment(insert: On<Insert<Equipment>>, mut changes: ResMut<EquipmentChanges>) {
    changes.0.push(insert.entity);
}

fn note_removal(remove: On<Remove<Equipment>>, mut changes: ResMut<EquipmentChanges>) {
    changes.0.push(remove.entity);
}

fn note_arrival(
    add: On<Add<(MotionId, Replicated)>>,
    equipped: Query<(), With<Equipment>>,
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
    )>,
    items: Option<Res<ItemTable>>,
    registries: Option<Res<CurrentRegistries>>,
    seen: Res<SeenBy>,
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
                worn_stacks(equipment, seen.0, &names)
            });
            events.push(tile, id, EntityEvent::Data(stacks.into()));
        }
    }
}

fn worn_stacks(equipment: &Equipment, seen: SeenStack, names: &RegistryNames<'_>) -> WornStacks {
    EquipmentSlot::ALL
        .into_iter()
        .filter_map(|slot| {
            let stack = seen(slot, equipment.get(slot)?.clone())?;
            match bounded(&stack, names) {
                Ok(stack) => Some((slot, stack)),
                Err(error) => {
                    tracing::warn!(
                        slot = slot.name(),
                        "a worn stack has no wire form: {error:?}"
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
        "a worn stack is over {MAX_SEEN_STACK} bytes, so its viewers see it without components"
    );
    WireStack::write(Some(&ItemTemplate::new(stack.kind, stack.count)), names)
}
