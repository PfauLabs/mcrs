use alloc::vec::Vec;
use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Insert, Remove};
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_inventory_player::ArmourSlot;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack::{ItemStack, ItemTemplate};
use mcrs_minecraft_player_holders::PlayerHolders;

use crate::inventory_sync_plugin::{InventoryServerSet, configure_sync};

#[derive(Debug, Default)]
pub struct InventoryEquipmentPlugin;

impl Plugin for InventoryEquipmentPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimInventoryEquipmentPlugin);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DimInventoryEquipmentPlugin;

impl Plugin for DimInventoryEquipmentPlugin {
    fn build(&self, app: &mut App) {
        configure_sync(app);
        app.add_message::<SlotChanged>()
            .init_resource::<RewrittenEquipment>()
            .add_observer(note_write)
            .add_observer(note_removal)
            .add_systems(
                FixedUpdate,
                wear_inventory
                    .run_if(on_message::<SlotChanged>.or_eager(player_changed))
                    .in_set(InventoryServerSet::Sync),
            );
    }
}

fn worn_slots(selected: Selected) -> [(EquipmentSlot, u16); 6] {
    [
        (EquipmentSlot::MainHand, u16::from(selected.0)),
        (EquipmentSlot::OffHand, OFF_HAND),
        (EquipmentSlot::Feet, ArmourSlot::Feet.index()),
        (EquipmentSlot::Legs, ArmourSlot::Legs.index()),
        (EquipmentSlot::Chest, ArmourSlot::Chest.index()),
        (EquipmentSlot::Head, ArmourSlot::Head.index()),
    ]
}

#[derive(Resource, Debug, Default)]
struct RewrittenEquipment(Vec<Entity>);

fn note_write(
    insert: On<Insert<Equipment>>,
    players: Query<(), With<PlayerHolders>>,
    mut rewritten: ResMut<RewrittenEquipment>,
) {
    if players.contains(insert.entity) {
        rewritten.0.push(insert.entity);
    }
}

fn note_removal(
    remove: On<Remove<Equipment>>,
    players: Query<(), With<PlayerHolders>>,
    mut rewritten: ResMut<RewrittenEquipment>,
) {
    if players.contains(remove.entity) {
        rewritten.0.push(remove.entity);
    }
}

type NewSelection = (Changed<Selected>, With<PlayerHolders>);

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn player_changed(rewritten: Res<RewrittenEquipment>, selections: Query<(), NewSelection>) -> bool {
    !rewritten.0.is_empty() || !selections.is_empty()
}

fn wear_inventory(
    mut changes: MessageReader<SlotChanged>,
    mut rewritten: ResMut<RewrittenEquipment>,
    selections: Query<Entity, NewSelection>,
    players: Query<(&Slots, &Selected), With<PlayerHolders>>,
    mut stacks: Stacks,
    mut touched: Local<Vec<Entity>>,
    mut commands: Commands,
) {
    touched.append(&mut rewritten.0);
    touched.extend(&selections);
    touched.extend(changes.read().map(|change| change.slot).filter_map(|slot| {
        let (_, &selected) = players.get(slot.holder).ok()?;
        worn_slots(selected)
            .iter()
            .any(|&(_, index)| index == slot.index)
            .then_some(slot.holder)
    }));
    touched.sort_unstable();
    touched.dedup();
    for player in touched.drain(..) {
        let Ok((slots, &selected)) = players.get(player) else {
            continue;
        };
        let worn = worn_slots(selected).map(|(slot, index)| {
            let stack = slots
                .get(usize::from(index))
                .and_then(|stack| stacks.to_value(stack))
                .map(ItemStack::into_template);
            (slot, stack)
        });
        commands
            .entity(player)
            .queue_silenced(move |player: EntityWorldMut| wear(player, worn));
    }
}

fn wear(mut player: EntityWorldMut, worn: [(EquipmentSlot, Option<ItemTemplate>); 6]) {
    let current = player.get::<Equipment>();
    if worn
        .iter()
        .all(|(slot, stack)| current.and_then(|current| current.get(*slot)) == stack.as_ref())
    {
        return;
    }
    let mut equipment = current.cloned().unwrap_or_default();
    for (slot, stack) in worn {
        equipment.set(slot, stack);
    }
    player.insert(equipment);
    let entity = player.id();
    let mut rewritten = player.into_world_mut().resource_mut::<RewrittenEquipment>();
    rewritten.0.retain(|noted| *noted != entity);
}
