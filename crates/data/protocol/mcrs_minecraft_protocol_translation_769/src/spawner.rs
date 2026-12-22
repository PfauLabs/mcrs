use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::KeySubstitute;

use crate::data::{KEY_RENAMES, KEY_SUBSTITUTES};

const ENTITY_TYPE: &str = "minecraft:entity_type";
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

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    if let NbtTag::Compound(block) = tag {
        spawns(block);
    }
    0
}

fn spawns(block: &mut NbtCompound) {
    for (name, value) in &mut block.child_tags {
        match value {
            NbtTag::Compound(data) if SPAWN_DATA.contains(&name.as_str()) => spawn(data),
            NbtTag::Compound(config) if TRIAL_CONFIGS.contains(&name.as_str()) => spawns(config),
            NbtTag::List(entries) if POTENTIALS.contains(&name.as_str()) => {
                for entry in entries {
                    if let NbtTag::Compound(entry) = entry
                        && let Some(NbtTag::Compound(data)) = child(entry, "data")
                    {
                        spawn(data);
                    }
                }
            }
            _ => {}
        }
    }
}

fn child<'a>(compound: &'a mut NbtCompound, name: &str) -> Option<&'a mut NbtTag> {
    mcrs_minecraft_protocol_translation_rules::child_mut(compound, name)
}

fn spawn(data: &mut NbtCompound) {
    if let Some(NbtTag::Compound(entity)) = child(data, "entity") {
        spawned(entity);
    }
}

fn spawned(entity: &mut NbtCompound) {
    let id = entity.get_string("id").map(ToString::to_string);
    if let Some(id) = &id
        && let Some(row) = [&KEY_SUBSTITUTES[..], &KEY_RENAMES[..]]
            .into_iter()
            .flat_map(|table| KeySubstitute::rows(table, id))
            .find(|row| row.registry == ENTITY_TYPE)
    {
        entity.put_string("id", row.substitute.to_string());
    }
    if let Some(passengers) = child(entity, "Passengers")
        && let NbtTag::List(passengers) = passengers
    {
        for passenger in passengers {
            if let NbtTag::Compound(passenger) = passenger {
                spawned(passenger);
            }
        }
    }
    let Some(position) = entity
        .child_tags
        .iter()
        .position(|(name, _)| name == "equipment")
    else {
        return;
    };
    let (_, NbtTag::Compound(equipment)) = entity.child_tags.remove(position) else {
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
    let (Some(saddle), Some(id)) = (equipment.get("saddle"), id.as_deref()) else {
        return;
    };
    if BOOLEAN_SADDLED.contains(&id) {
        entity.put_byte("Saddle", 1);
    } else if HORSE_FAMILY.contains(&id) {
        entity.put("SaddleItem", saddle.clone());
    }
}
