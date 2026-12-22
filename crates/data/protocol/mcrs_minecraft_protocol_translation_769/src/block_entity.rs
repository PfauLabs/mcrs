use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::child_mut;
use mcrs_minecraft_text::field_name::{COMPONENTS, ID};

use crate::body::{self, HOVERS};
use crate::event::take;
use crate::saved::lock_down;
use crate::{reference, spawner};

const SIDES: [&str; 2] = ["front_text", "back_text"];
const MESSAGES: [&str; 2] = ["messages", "filtered_messages"];
const NAMES: [&str; 3] = ["CustomName", "custom_name", "LastOutput"];
const LOCK: &str = "lock";
const PATCHED_ITEM: &str = "minecraft:stone";

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    let NbtTag::Compound(block) = tag else {
        return 0;
    };
    let mut lost = spawner::spawns(block);
    lost = lost.saturating_add(texts(block));
    let lock = take(block, LOCK).map(|mut lock| {
        lost = lost.saturating_add(lock_down(&HOVERS, &mut lock).unwrap_or(1));
        lock
    });
    let components = take(block, COMPONENTS).map(|components| {
        let mut item = NbtCompound::new();
        item.put_string(ID, PATCHED_ITEM.into());
        item.put(COMPONENTS, components);
        lost = lost.saturating_add(reference::stack(&mut item));
        take(&mut item, COMPONENTS)
    });
    lost = lost.saturating_add(reference::compound(block));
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
