use alloc::string::ToString;

use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::same_key;

use crate::data::KEY_SUBSTITUTES;

const BLOCK: &str = "minecraft:block";
const CREAKING_HEART: &str = "minecraft:creaking_heart";
const STATE: &str = "creaking_heart_state";
const ACTIVE: &str = "active";
const AWAKE: &str = "awake";
const UPROOTED: &str = "uprooted";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Property {
    pub(crate) name: &'static str,
    pub(crate) value: &'static str,
}

fn renamed(direction: Direction, name: &str) -> Option<&'static str> {
    match direction {
        Direction::Down if name == STATE => Some(ACTIVE),
        Direction::Up if name == ACTIVE => Some(STATE),
        _ => None,
    }
}

pub(crate) fn property(direction: Direction, name: &str, value: &str) -> Option<Property> {
    let name = renamed(direction, name)?;
    let value = match direction {
        Direction::Down if value == AWAKE => "true",
        Direction::Down => "false",
        Direction::Up if value == "true" => AWAKE,
        Direction::Up => UPROOTED,
    };
    Some(Property { name, value })
}

pub(crate) fn debug_stick(direction: Direction, state: &mut NbtTag) -> u64 {
    let NbtTag::Compound(state) = state else {
        return 0;
    };
    let before = state.child_tags.len();
    if direction == Direction::Down {
        state
            .child_tags
            .retain(|(block, _)| !source_only_block(block));
    }
    for (block, property) in &mut state.child_tags {
        if same_key(block, CREAKING_HEART)
            && let NbtTag::String(property) = property
            && let Some(name) = renamed(direction, property)
        {
            *property = name.to_string();
        }
    }
    u64::try_from(before.saturating_sub(state.child_tags.len())).unwrap_or(u64::MAX)
}

fn source_only_block(block: &str) -> bool {
    KEY_SUBSTITUTES
        .iter()
        .any(|row| row.registry == BLOCK && row.key != row.substitute && same_key(row.key, block))
}
