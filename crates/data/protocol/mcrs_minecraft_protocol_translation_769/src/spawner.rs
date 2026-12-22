use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{KeySubstitute, child_mut, full_key, same_key};

use crate::body;
use crate::data::KEY_SUBSTITUTES;
use crate::event::take;

const ENTITY_TYPE: &str = "minecraft:entity_type";
const TEXT_DISPLAY: &str = "minecraft:text_display";
const HORSE_FAMILY: [&str; 6] = [
    "minecraft:horse",
    "minecraft:donkey",
    "minecraft:mule",
    "minecraft:skeleton_horse",
    "minecraft:zombie_horse",
    "minecraft:camel",
];
const BOOLEAN_SADDLED: [&str; 2] = ["minecraft:pig", "minecraft:strider"];
const HANDS: [&str; 2] = ["mainhand", "offhand"];
const ARMOR: [&str; 4] = ["feet", "legs", "chest", "head"];
const SPAWN_DATA: [&str; 2] = ["SpawnData", "spawn_data"];
const POTENTIALS: [&str; 2] = ["SpawnPotentials", "spawn_potentials"];
const TRIAL_CONFIGS: [&str; 2] = ["normal_config", "ominous_config"];

pub(crate) fn spawns(block: &mut NbtCompound) -> u64 {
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
        && let Some(row) = KeySubstitute::rows(&KEY_SUBSTITUTES, &full_key(id))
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
    equip(entity, id.as_deref());
    lost
}

fn equip(entity: &mut NbtCompound, id: Option<&str>) {
    let Some(NbtTag::Compound(equipment)) = take(entity, "equipment") else {
        return;
    };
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
    let (Some(saddle), Some(id)) = (equipment.get("saddle"), id) else {
        return;
    };
    let saddled = |known: &[&str]| known.iter().any(|known| same_key(known, id));
    if saddled(&BOOLEAN_SADDLED) {
        entity.put_byte("Saddle", 1);
    } else if saddled(&HORSE_FAMILY) {
        entity.put("SaddleItem", saddle.clone());
    }
}
