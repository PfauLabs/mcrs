use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::system::{Commands, Local, Query, Res};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_enchantment_effects::{EnchantmentEffects, stack_modifiers};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_slots::{Selected, SlotChanged, Slots};
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier};
use mcrs_minecraft_inventory_menu::worn_slot;
use mcrs_minecraft_inventory_player::{EquipSlot, OFF_HAND};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_resource::ResourceLocationBuf;

#[derive(Component, Default)]
pub(crate) struct EquipmentModifiers {
    given: [Vec<(Attribute, ResourceLocationBuf)>; EquipmentSlot::ALL.len()],
}

pub(crate) fn apply_equipment_attributes(
    mut changes: MessageReader<SlotChanged>,
    reselected: Query<Entity, (With<Player>, Changed<Selected>)>,
    mut players: Query<(&Slots, &Selected, Option<&mut EquipmentModifiers>), With<Player>>,
    stacks: Stacks,
    effects: Res<EnchantmentEffects>,
    mut dirty: Local<Vec<(Entity, EquipmentSlot)>>,
    mut next: Local<Vec<(Attribute, InstanceModifier)>>,
    mut commands: Commands,
) {
    dirty.clear();
    for change in changes.read() {
        let holder = change.slot.holder;
        let Ok((_, &selected, _)) = players.get(holder) else {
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
    dirty.sort_unstable_by_key(|&(player, slot)| (player, slot as u8));
    dirty.dedup();
    for changed in dirty.chunk_by(|left, right| left.0 == right.0) {
        let Some(&(player, _)) = changed.first() else {
            continue;
        };
        let Ok((slots, &selected, modifiers)) = players.get_mut(player) else {
            continue;
        };
        let mut fresh = None;
        let modifiers = match modifiers {
            Some(modifiers) => modifiers.into_inner(),
            None => fresh.insert(EquipmentModifiers::default()),
        };
        for &(_, slot) in changed {
            let Some(given) = modifiers.given.get_mut(slot as usize) else {
                continue;
            };
            for (attribute, id) in given.drain(..) {
                commands.trigger(AttributeEdit::instance(
                    player,
                    attribute,
                    InstanceEdit::Remove(id),
                ));
            }
        }
        for &(_, slot) in changed {
            let Some(given) = modifiers.given.get_mut(slot as usize) else {
                continue;
            };
            let view = inventory_index(slot, selected)
                .and_then(|index| slots.get(usize::from(index)))
                .and_then(|stack| stacks.view(stack));
            let Some(view) = view else {
                continue;
            };
            stack_modifiers(&effects, view.get(), view.get(), slot, &mut next);
            for (attribute, modifier) in next.drain(..) {
                given.push((attribute, modifier.id().to_buf()));
                commands.trigger(AttributeEdit::instance(
                    player,
                    attribute,
                    InstanceEdit::Put(modifier),
                ));
            }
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
