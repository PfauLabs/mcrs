use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::system::{Commands, Local, Query, Res};
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_enchantment_effects::{EnchantmentEffects, stack_modifiers};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_shared::PersistedForm;
use mcrs_minecraft_engine_slots::{Selected, SlotChanged, Slots};
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier, ModifierKind};
use mcrs_minecraft_inventory_menu::worn_slot;
use mcrs_minecraft_inventory_player::{EquipSlot, OFF_HAND};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::Durability;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::{Deserialize, Serialize};

#[derive(Component, Default)]
pub(crate) struct EquipmentModifiers {
    given: [Vec<(Attribute, InstanceModifier)>; EquipmentSlot::ALL.len()],
}

#[derive(Serialize, Deserialize)]
pub(crate) struct CarriedEquipmentModifiers {
    given: Vec<CarriedModifier>,
}

#[derive(Serialize, Deserialize)]
struct CarriedModifier {
    slot: EquipmentSlot,
    attribute: Attribute,
    id: ResourceLocationBuf,
    amount: f64,
    operation: ModifierOperation,
    kind: ModifierKind,
}

impl PersistedForm<EquipmentModifiers> for CarriedEquipmentModifiers {
    fn from_value(modifiers: &EquipmentModifiers) -> Self {
        let given = EquipmentSlot::ALL
            .into_iter()
            .zip(&modifiers.given)
            .flat_map(|(slot, given)| {
                given
                    .iter()
                    .map(move |(attribute, modifier)| CarriedModifier {
                        slot,
                        attribute: *attribute,
                        id: modifier.id().to_buf(),
                        amount: modifier.amount(),
                        operation: modifier.operation(),
                        kind: modifier.kind(),
                    })
            })
            .collect();
        Self { given }
    }

    fn into_value(self) -> Result<EquipmentModifiers, String> {
        let mut modifiers = EquipmentModifiers::default();
        for carried in self.given {
            if let Some(given) = modifiers.given.get_mut(carried.slot as usize) {
                let modifier = InstanceModifier::new(
                    carried.id,
                    carried.amount,
                    carried.operation,
                    carried.kind,
                );
                given.push((carried.attribute, modifier));
            }
        }
        Ok(modifiers)
    }
}

pub(crate) fn apply_equipment_attributes(
    mut changes: MessageReader<SlotChanged>,
    reselected: Query<Entity, (With<Player>, Changed<Selected>)>,
    mut players: Query<(Entity, &Slots, &Selected, Option<&mut EquipmentModifiers>), With<Player>>,
    stacks: Stacks,
    effects: Res<EnchantmentEffects>,
    mut dirty: Local<Vec<(Entity, EquipmentSlot)>>,
    mut next: Local<[Vec<(Attribute, InstanceModifier)>; EquipmentSlot::ALL.len()]>,
    mut commands: Commands,
) {
    dirty.clear();
    for change in changes.read() {
        let holder = change.slot.holder;
        let Ok((_, _, &selected, _)) = players.get(holder) else {
            continue;
        };
        dirty.extend(
            EquipmentSlot::ALL
                .into_iter()
                .filter(|&slot| inventory_index(slot, selected) == Some(change.slot.index))
                .map(|slot| (holder, slot)),
        );
    }
    dirty.extend(
        reselected
            .iter()
            .map(|player| (player, EquipmentSlot::MainHand)),
    );
    let rebaked = effects.is_changed();
    for (player, .., modifiers) in players.iter_mut() {
        if rebaked || modifiers.is_some_and(|modifiers| modifiers.is_added()) {
            dirty.extend(EquipmentSlot::ALL.map(|slot| (player, slot)));
        }
    }
    dirty.sort_unstable_by_key(|&(player, slot)| (player, slot as u8));
    dirty.dedup();
    for changed in dirty.chunk_by(|left, right| left.0 == right.0) {
        let Some(&(player, _)) = changed.first() else {
            continue;
        };
        let Ok((_, slots, &selected, modifiers)) = players.get_mut(player) else {
            continue;
        };
        let mut fresh = None;
        let modifiers = match modifiers {
            Some(modifiers) => modifiers.into_inner(),
            None => fresh.insert(EquipmentModifiers::default()),
        };
        for &(_, slot) in changed {
            let Some(next) = next.get_mut(slot as usize) else {
                continue;
            };
            next.clear();
            let view = inventory_index(slot, selected)
                .and_then(|index| slots.get(usize::from(index)))
                .and_then(|stack| stacks.view(stack))
                .filter(|view| !Durability::of(view).is_some_and(Durability::is_broken));
            if let Some(view) = view {
                stack_modifiers(&effects, view.get(), view.get(), slot, next);
            }
        }
        if changed
            .iter()
            .all(|&(_, slot)| modifiers.given.get(slot as usize) == next.get(slot as usize))
        {
            continue;
        }
        for &(_, slot) in changed {
            let Some(given) = modifiers.given.get_mut(slot as usize) else {
                continue;
            };
            for (attribute, modifier) in given.drain(..) {
                commands.trigger(AttributeEdit::instance(
                    player,
                    attribute,
                    InstanceEdit::Remove(modifier.id().to_buf()),
                ));
            }
        }
        for &(_, slot) in changed {
            let (Some(given), Some(next)) = (
                modifiers.given.get_mut(slot as usize),
                next.get_mut(slot as usize),
            ) else {
                continue;
            };
            for (attribute, modifier) in next.iter() {
                commands.trigger(AttributeEdit::instance(
                    player,
                    *attribute,
                    InstanceEdit::Put(modifier.clone()),
                ));
            }
            given.append(next);
        }
        if let Some(fresh) = fresh
            && fresh.given.iter().any(|given| !given.is_empty())
        {
            commands.entity(player).insert(fresh);
        }
    }
}

fn inventory_index(slot: EquipmentSlot, selected: Selected) -> Option<u16> {
    if slot == EquipmentSlot::MainHand {
        return Some(u16::from(selected.0));
    }
    worn_slot(slot).map(|worn| match worn {
        EquipSlot::Armour(armour) => armour.index(),
        EquipSlot::OffHand => OFF_HAND,
    })
}
