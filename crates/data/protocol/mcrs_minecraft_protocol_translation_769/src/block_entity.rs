use alloc::borrow::Cow;
use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::nbt::{NbtCompound, NbtTag, TagRef};
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{KeySubstitute, Position, same_key};
use mcrs_minecraft_text::field_name::{COMPONENTS, ID};

use crate::body::{self, NBT_RULES};
use crate::data::KEY_SUBSTITUTES;
use crate::entity::{Saddle, saddle_of};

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
    let lock = block.remove(LOCK).and_then(|mut lock| {
        NBT_RULES
            .keeps_lock(Direction::Down, &mut lock, &mut lost)
            .then_some(lock)
    });
    let components = block.remove(COMPONENTS).map(|components| {
        let mut item = NbtCompound::new();
        item.insert(ID, NbtTag::String(PATCHED_ITEM.into()));
        item.insert(COMPONENTS, components);
        lost = lost.saturating_add(body::stack(&mut item));
        item.remove(COMPONENTS)
    });
    lost = lost.saturating_add(body::compound(block, Position::Entity));
    if let Some(lock) = lock {
        block.insert(LOCK, lock);
    }
    if let Some(Some(components)) = components {
        block.insert(COMPONENTS, components);
    }
    lost
}

fn texts(block: &mut NbtCompound) -> u64 {
    let mut lost = 0u64;
    for name in NAMES {
        if let Some(name) = block.get_mut(name) {
            lost = lost.saturating_add(body::json(name));
        }
    }
    for side in SIDES {
        let Some(NbtTag::Compound(side)) = block.get_mut(side) else {
            continue;
        };
        for messages in MESSAGES {
            if let Some(NbtTag::List(lines)) = side.get_mut(messages) {
                for line in lines.items_mut() {
                    lost = lost.saturating_add(body::json(line));
                }
            }
        }
    }
    lost
}

fn spawns(block: &mut NbtCompound) -> u64 {
    let mut lost = 0u64;
    for (name, value) in block.iter_mut() {
        lost = lost.saturating_add(match value {
            NbtTag::Compound(data) if SPAWN_DATA.contains(&name) => spawn(data),
            NbtTag::Compound(config) if TRIAL_CONFIGS.contains(&name) => spawns(config),
            NbtTag::List(entries) if POTENTIALS.contains(&name) => {
                entries.items_mut().iter_mut().fold(0, |lost: u64, entry| {
                    let NbtTag::Compound(entry) = entry else {
                        return lost;
                    };
                    match entry.get_mut("data") {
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
    match data.get_mut("entity") {
        Some(NbtTag::Compound(entity)) => spawned(entity),
        _ => 0,
    }
}

fn spawned(entity: &mut NbtCompound) -> u64 {
    let id = entity.get_str("id").map(Cow::into_owned);
    if let Some(id) = &id
        && let Some(row) = KeySubstitute::rows(&KEY_SUBSTITUTES, id)
            .iter()
            .find(|row| row.registry == ENTITY_TYPE)
    {
        entity.insert("id", row.substitute.to_string());
    }
    let mut lost = 0u64;
    if let Some(name) = entity.get_mut("CustomName") {
        lost = body::json(name);
    }
    if id.as_deref().is_some_and(|id| same_key(TEXT_DISPLAY, id))
        && let Some(shown) = entity.get_mut("text")
    {
        lost = lost.saturating_add(body::json(shown));
    }
    if let Some(NbtTag::List(passengers)) = entity.get_mut("Passengers") {
        for passenger in passengers.items_mut() {
            if let NbtTag::Compound(passenger) = passenger {
                lost = lost.saturating_add(spawned(passenger));
            }
        }
    }
    lost.saturating_add(equip(entity, id.as_deref()))
}

fn equip(entity: &mut NbtCompound, id: Option<&str>) -> u64 {
    let Some(NbtTag::Compound(equipment)) = entity.remove("equipment") else {
        return 0;
    };
    for (list, slots) in [("HandItems", &HANDS[..]), ("ArmorItems", &ARMOR[..])] {
        if slots.iter().any(|slot| equipment.contains_key(slot)) {
            let stacks: Vec<NbtTag> = slots
                .iter()
                .map(|slot| {
                    equipment
                        .get(slot)
                        .map_or_else(|| NbtTag::Compound(NbtCompound::new()), TagRef::to_tag)
                })
                .collect();
            entity.insert(list, stacks);
        }
    }
    if let Some(body) = equipment.get("body") {
        entity.insert("body_armor_item", body.to_tag());
    }
    let Some(stack) = equipment.get("saddle") else {
        return 0;
    };
    let (key, saddle) = match id.and_then(|id| saddle_of(|mob| same_key(mob.as_static_str(), id))) {
        Some(Saddle::Boolean { .. }) => ("Saddle", 1_i8.into()),
        Some(Saddle::HorseFlag) => ("SaddleItem", stack.to_tag()),
        None => return 1,
    };
    entity.insert(key, saddle);
    0
}
