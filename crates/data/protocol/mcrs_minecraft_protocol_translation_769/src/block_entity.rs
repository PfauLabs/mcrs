use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{KeySubstitute, child_mut, same_key};
use mcrs_minecraft_text::field_name::{COMPONENTS, ID};

use crate::body::{self, NBT_RULES};
use crate::data::KEY_SUBSTITUTES;
use crate::entity::{Saddle, saddle_of};
use crate::text::take;

const SIDES: [&str; 2] = ["front_text", "back_text"];
const MESSAGES: [&str; 2] = ["messages", "filtered_messages"];
const NAMES: [&str; 3] = ["CustomName", "custom_name", "LastOutput"];
const LOCK: &str = "lock";
const PATCHED_ITEM: &str = "minecraft:stone";

const ENTITY_TYPE: &str = "minecraft:entity_type";
const TEXT_DISPLAY: &str = "minecraft:text_display";
const HANDS: [&str; 2] = ["mainhand", "offhand"];
const ARMOR: [&str; 4] = ["feet", "legs", "chest", "head"];
const SPAWN_DATA: [&str; 2] = ["SpawnData", "spawn_data"];
const POTENTIALS: [&str; 2] = ["SpawnPotentials", "spawn_potentials"];
const TRIAL_CONFIGS: [&str; 2] = ["normal_config", "ominous_config"];

pub(crate) fn down(tag: &mut NbtTag) -> u64 {
    let NbtTag::Compound(block) = tag else {
        return 0;
    };
    let mut lost = spawns(block);
    lost = lost.saturating_add(texts(block));
    let lock = take(block, LOCK).and_then(|mut lock| {
        NBT_RULES
            .keeps_lock(Direction::Down, &mut lock, &mut lost)
            .then_some(lock)
    });
    let components = take(block, COMPONENTS).map(|components| {
        let mut item = NbtCompound::new();
        item.put_string(ID, PATCHED_ITEM.into());
        item.put(COMPONENTS, components);
        lost = lost.saturating_add(body::stack(&mut item));
        take(&mut item, COMPONENTS)
    });
    lost = lost.saturating_add(body::compound(block));
    NBT_RULES.map_short_keys(block);
    if let Some(lock) = lock {
        block.put(LOCK, lock);
    }
    if let Some(Some(components)) = components {
        block.put(COMPONENTS, components);
    }
    lost
}

fn texts(block: &mut NbtCompound) -> u64 {
    let mut lost = 0u64;
    for name in NAMES {
        if let Some(name) = child_mut(block, name) {
            lost = lost.saturating_add(body::json(name));
        }
    }
    for side in SIDES {
        let Some(NbtTag::Compound(side)) = child_mut(block, side) else {
            continue;
        };
        for messages in MESSAGES {
            if let Some(NbtTag::List(lines)) = child_mut(side, messages) {
                for line in lines {
                    lost = lost.saturating_add(body::json(line));
                }
            }
        }
    }
    lost
}

fn spawns(block: &mut NbtCompound) -> u64 {
    let mut lost = 0u64;
    for (name, value) in &mut block.child_tags {
        lost = lost.saturating_add(match value {
            NbtTag::Compound(data) if SPAWN_DATA.contains(&name.as_str()) => spawn(data),
            NbtTag::Compound(config) if TRIAL_CONFIGS.contains(&name.as_str()) => spawns(config),
            NbtTag::List(entries) if POTENTIALS.contains(&name.as_str()) => {
                entries.iter_mut().fold(0, |lost: u64, entry| {
                    let NbtTag::Compound(entry) = entry else {
                        return lost;
                    };
                    match child_mut(entry, "data") {
                        Some(NbtTag::Compound(data)) => lost.saturating_add(spawn(data)),
                        _ => lost,
                    }
                })
            }
            _ => 0,
        });
    }
    lost
}

fn spawn(data: &mut NbtCompound) -> u64 {
    match child_mut(data, "entity") {
        Some(NbtTag::Compound(entity)) => spawned(entity),
        _ => 0,
    }
}

fn spawned(entity: &mut NbtCompound) -> u64 {
    let id = entity.get_string("id").map(ToString::to_string);
    if let Some(id) = &id
        && let Some(row) = KeySubstitute::rows(&KEY_SUBSTITUTES, id)
            .iter()
            .find(|row| row.registry == ENTITY_TYPE)
    {
        entity.put_string("id", row.substitute.to_string());
    }
    let mut lost = 0u64;
    if let Some(name) = child_mut(entity, "CustomName") {
        lost = body::json(name);
    }
    if id.as_deref().is_some_and(|id| same_key(TEXT_DISPLAY, id))
        && let Some(shown) = child_mut(entity, "text")
    {
        lost = lost.saturating_add(body::json(shown));
    }
    if let Some(NbtTag::List(passengers)) = child_mut(entity, "Passengers") {
        for passenger in passengers {
            if let NbtTag::Compound(passenger) = passenger {
                lost = lost.saturating_add(spawned(passenger));
            }
        }
    }
    lost.saturating_add(equip(entity, id.as_deref()))
}

fn equip(entity: &mut NbtCompound, id: Option<&str>) -> u64 {
    let Some(NbtTag::Compound(mut equipment)) = take(entity, "equipment") else {
        return 0;
    };
    NBT_RULES.map_short_equipment_keys(&mut equipment);
    for (list, slots) in [("HandItems", &HANDS[..]), ("ArmorItems", &ARMOR[..])] {
        if slots.iter().any(|slot| equipment.get(slot).is_some()) {
            let stacks: Vec<NbtTag> = slots
                .iter()
                .map(|slot| {
                    equipment
                        .get(slot)
                        .cloned()
                        .unwrap_or_else(|| NbtTag::Compound(NbtCompound::new()))
                })
                .collect();
            entity.put_list(list, stacks);
        }
    }
    if let Some(body) = equipment.get("body") {
        entity.put("body_armor_item", body.clone());
    }
    let Some(stack) = equipment.get("saddle") else {
        return 0;
    };
    match id.and_then(|id| saddle_of(|mob| same_key(mob.as_static_str(), id))) {
        Some(Saddle::Boolean { .. }) => entity.put_byte("Saddle", 1),
        Some(Saddle::HorseFlag) => entity.put("SaddleItem", stack.clone()),
        None => return 1,
    }
    0
}
