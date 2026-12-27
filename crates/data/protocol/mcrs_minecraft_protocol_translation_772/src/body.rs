use alloc::string::ToString;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_7;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};
use mcrs_minecraft_protocol_translation_rules::{
    CompoundWalk, KeyWalk, ListSounds, NbtRules, ObjectContent, Place, Refused, Side, SoundIdKey,
    SoundRule, TextForm, ValueRule, full_key, substitute_key,
};
use mcrs_minecraft_text::parse_hyphenated_uuid;

use crate::data::{BLOCK_RULES, KEY_RENAMES, KEY_SUBSTITUTES};

const BLOCK: &str = "minecraft:block";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];
const UUID_INTS: usize = 4;
const ENTITY_DATA: &str = "entity_data";
const ID: &str = "id";

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_7),
    down_source: Side::Older,
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Nbt,
    finish: None,
    conversions: &CONVERSIONS,
    fields: &[],
    uuid: Some(int_or_hyphenated_uuid),
    atlases: &[],
    objects: ObjectContent::Literal,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &KEY_RENAMES,
    reads: |_, _| false,
};

static CONVERSIONS: [ValueRule; 5] = [
    ValueRule {
        place: Place::Component(DataComponentType::EntityData),
        convert: older_forms,
    },
    ValueRule {
        place: Place::Component(DataComponentType::BlockEntityData),
        convert: older_forms,
    },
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

static WALK: CompoundWalk<()> = CompoundWalk {
    keys: KeyWalk::flat(
        |(), key| substitute_key(&KEY_SUBSTITUTES, key),
        SoundRule::of(
            Schema::of(PROTOCOL_1_21_7),
            0,
            ListSounds::PerString,
            SoundIdKey::Skip,
        ),
    ),
    reshape: |_, _| {},
    field: |_, _, _| None,
    predicates: |_, _| 0,
};

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    WALK.tag(&HOVERS, Direction::Down, tag, ())
}

fn int_or_hyphenated_uuid(value: Option<&NbtTag>) -> bool {
    match value {
        Some(NbtTag::IntArray(ints)) => ints.len() == UUID_INTS,
        Some(NbtTag::List(ints)) => {
            ints.len() == UUID_INTS && ints.iter().all(|int| matches!(int, NbtTag::Int(_)))
        }
        Some(NbtTag::String(text)) => parse_hyphenated_uuid(text).is_some(),
        _ => false,
    }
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
    let mut lost = listed.saturating_sub(occupants.len()) as u64;
    for occupant in occupants {
        lost = lost.saturating_add(HOVERS.tree(hop, occupant));
    }
    Ok(lost)
}

fn older_forms(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    Ok(match hop {
        Direction::Down => 0,
        Direction::Up => HOVERS.tree(hop, value),
    })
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
