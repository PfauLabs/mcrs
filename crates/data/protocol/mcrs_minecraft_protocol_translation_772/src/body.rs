use alloc::string::ToString;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_7;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    ListSounds, NbtRules, ObjectContent, Place, Refused, SoundIdKey, SoundRule, TypedData,
    ValueRule, full_key,
};

use crate::data::{BLOCK_RULES, KEY_RENAMES, KEY_SUBSTITUTES};

const BLOCK: &str = "minecraft:block";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];
const ENTITY_DATA: &str = "entity_data";
const ID: &str = "id";

pub(crate) static NBT_RULES: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_7),
    keys: &KEY_SUBSTITUTES,
    conversions: &CONVERSIONS,
    objects: ObjectContent::Literal,
    blocks: &BLOCK_RULES,
    key_renames: &KEY_RENAMES,
    sound: Some(SoundRule {
        degraded: 0,
        lists: ListSounds::PerString,
        sound_id: SoundIdKey::Skip,
    }),
    typed: TypedData::UpForms,
    ..NbtRules::EMPTY
};

static CONVERSIONS: [ValueRule; 3] = [
    ValueRule {
        place: Place::Component(DataComponentType::Profile),
        convert: skin_patch,
    },
    ValueRule {
        place: Place::Component(DataComponentType::DebugStickState),
        convert: renamed_blocks,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Bees),
        convert: typed_occupants,
    },
];

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    NBT_RULES.saved_data(Direction::Down, tag)
}

fn skin_patch(hop: Direction, profile: &mut NbtTag) -> Result<u64, Refused> {
    let NbtTag::Compound(profile) = profile else {
        return Ok(0);
    };
    Ok(u64::from(hop == Direction::Down && remove_skin(profile)))
}

fn remove_skin(profile: &mut NbtCompound) -> bool {
    let listed = profile.child_tags.len();
    profile
        .child_tags
        .retain(|(key, _)| !SKIN_PATCH.contains(&key.as_str()));
    profile.child_tags.len() != listed
}

fn typed_occupants(hop: Direction, bees: &mut NbtTag) -> Result<u64, Refused> {
    let NbtTag::List(occupants) = bees else {
        return Ok(0);
    };
    if hop == Direction::Down {
        return Ok(0);
    }
    let listed = occupants.len();
    occupants.retain(|occupant| {
        matches!(occupant, NbtTag::Compound(occupant) if occupant
            .get_compound(ENTITY_DATA)
            .is_some_and(|entity| entity.get_string(ID).is_some()))
    });
    Ok(listed.saturating_sub(occupants.len()) as u64)
}

fn renamed_blocks(hop: Direction, state: &mut NbtTag) -> Result<u64, Refused> {
    let NbtTag::Compound(state) = state else {
        return Ok(0);
    };
    for (block, _) in &mut state.child_tags {
        let full = full_key(block);
        let rename = KEY_RENAMES
            .iter()
            .filter(|row| row.registry == BLOCK)
            .find_map(|row| match hop {
                Direction::Down => (row.substitute == full).then_some(row.key),
                Direction::Up => (row.key == full).then_some(row.substitute),
            });
        if let Some(rename) = rename {
            *block = rename.to_string();
        }
    }
    Ok(0)
}
