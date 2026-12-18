use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Local, Populated};
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_attribute::{
    AttributeInstances, InstanceChange, InstanceEdit, InstanceModifier, ModifierKind,
};
use mcrs_minecraft_inventory_player::{ArmourSlot, OFF_HAND};
use mcrs_minecraft_item_equipment::{AttributeModifiers, SlotGroup};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::attribute_sources::{AttributeSources, configure_attribute_sources};

#[derive(Clone, Debug, PartialEq)]
struct AppliedEntry {
    attribute: Attribute,
    id: ResourceLocationBuf,
    amount: f64,
    operation: ModifierOperation,
}

#[derive(Component, Clone, Debug, Default)]
struct AppliedEquipmentModifiers {
    entries: Vec<AppliedEntry>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EquipmentAttributesPlugin;

impl Plugin for EquipmentAttributesPlugin {
    fn build(&self, app: &mut App) {
        configure_attribute_sources(app);
        if let Err(error) =
            app.try_register_required_components::<Player, AppliedEquipmentModifiers>()
        {
            tracing::error!("a player does not require equipment attribute tracking: {error}");
        }
        app.add_systems(
            FixedUpdate,
            sync_equipment_modifiers
                .in_set(AttributeSources)
                .ambiguous_with(AttributeSources),
        );
    }
}

#[derive(Clone, Copy)]
enum ActiveSlot {
    MainHand,
    OffHand,
    Feet,
    Legs,
    Chest,
    Head,
}

fn slot_matches(group: SlotGroup, slot: ActiveSlot) -> bool {
    match group {
        SlotGroup::Any => true,
        SlotGroup::Mainhand => matches!(slot, ActiveSlot::MainHand),
        SlotGroup::Offhand => matches!(slot, ActiveSlot::OffHand),
        SlotGroup::Hand => matches!(slot, ActiveSlot::MainHand | ActiveSlot::OffHand),
        SlotGroup::Feet => matches!(slot, ActiveSlot::Feet),
        SlotGroup::Legs => matches!(slot, ActiveSlot::Legs),
        SlotGroup::Chest => matches!(slot, ActiveSlot::Chest),
        SlotGroup::Head => matches!(slot, ActiveSlot::Head),
        SlotGroup::Armor => matches!(
            slot,
            ActiveSlot::Feet | ActiveSlot::Legs | ActiveSlot::Chest | ActiveSlot::Head
        ),
        SlotGroup::Body | SlotGroup::Saddle => false,
    }
}

fn sync_equipment_modifiers(
    stacks: Option<Stacks>,
    mut players: Populated<
        (
            &mut AttributeInstances,
            &mut AppliedEquipmentModifiers,
            Option<&Slots>,
            Option<&Selected>,
        ),
        With<Player>,
    >,
    mut desired: Local<Vec<AppliedEntry>>,
) {
    let Some(stacks) = stacks else {
        return;
    };
    for (mut instances, mut applied, slots, selected) in &mut players {
        desired.clear();
        if let Some(slots) = slots {
            let main_index = selected.map_or(0, |selected| usize::from(selected.0));
            let equipped = [
                (main_index, ActiveSlot::MainHand),
                (usize::from(OFF_HAND), ActiveSlot::OffHand),
                (usize::from(ArmourSlot::Feet.index()), ActiveSlot::Feet),
                (usize::from(ArmourSlot::Legs.index()), ActiveSlot::Legs),
                (usize::from(ArmourSlot::Chest.index()), ActiveSlot::Chest),
                (usize::from(ArmourSlot::Head.index()), ActiveSlot::Head),
            ];
            for (slot_index, active_slot) in equipped {
                let Some(stack_entity) = slots.get(slot_index) else {
                    continue;
                };
                let Some(view) = stacks.view(stack_entity) else {
                    continue;
                };
                let Some(modifiers): Option<AttributeModifiers<'_>> = view.get() else {
                    continue;
                };
                for modifier in modifiers.iter() {
                    if !slot_matches(modifier.slot, active_slot) {
                        continue;
                    }
                    let Some(&attribute) =
                        Attribute::ALL.get(usize::from(modifier.attribute.number()))
                    else {
                        continue;
                    };
                    let entry = AppliedEntry {
                        attribute,
                        id: modifier.id.to_buf(),
                        amount: modifier.amount,
                        operation: modifier.operation,
                    };
                    if let Some(existing) = desired
                        .iter_mut()
                        .find(|other| other.attribute == entry.attribute && other.id == entry.id)
                    {
                        *existing = entry;
                    } else {
                        desired.push(entry);
                    }
                }
            }
        }
        if *desired == applied.entries {
            continue;
        }
        let mut changed = false;
        for previous in &applied.entries {
            let still_present = desired
                .iter()
                .any(|next| next.attribute == previous.attribute && next.id == previous.id);
            if !still_present {
                match instances.bypass_change_detection().apply(
                    previous.attribute,
                    &InstanceEdit::Remove(previous.id.clone()),
                ) {
                    Ok(InstanceChange::Changed) => changed = true,
                    Ok(_) => {}
                    Err(error) => tracing::warn!(
                        attribute = ?previous.attribute,
                        %error,
                        "removing stale equipment modifier failed",
                    ),
                }
            }
        }
        for next in desired.iter() {
            if applied.entries.contains(next) {
                continue;
            }
            let edit = InstanceEdit::Put(InstanceModifier::new(
                next.id.clone(),
                next.amount,
                next.operation,
                ModifierKind::Transient,
            ));
            match instances
                .bypass_change_detection()
                .apply(next.attribute, &edit)
            {
                Ok(InstanceChange::Changed) => changed = true,
                Ok(_) => {}
                Err(error) => tracing::warn!(
                    attribute = ?next.attribute,
                    %error,
                    "putting equipment modifier failed",
                ),
            }
        }
        if changed {
            instances.set_changed();
        }
        applied.entries.clear();
        applied.entries.extend(desired.iter().cloned());
    }
}
