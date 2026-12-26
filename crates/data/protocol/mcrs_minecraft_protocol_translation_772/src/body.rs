use alloc::string::ToString;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_7;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};
use mcrs_minecraft_protocol_translation_rules::{
    KeyWalk, ListSounds, NbtConversion, NbtRules, ObjectContent, Place, SoundIdKey, SoundRule,
    Step, TextForm, apply_block_rules, filter_debug_stick, full_key, literal_object,
    substitute_key,
};
use mcrs_minecraft_text::parse_hyphenated_uuid;

use crate::data::{BLOCK_RULES, KEY_RENAMES, KEY_SUBSTITUTES};

const BLOCK: &str = "minecraft:block";
const COMPONENTS: &str = "components";
const DEBUG_STICK_STATE: &str = "minecraft:debug_stick_state";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];
const UUID_INTS: usize = 4;

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_7),
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Nbt,
    finish: None,
    conversions: &CONVERSIONS,
    uuid: Some(int_or_hyphenated_uuid),
    atlases: &[],
    objects: ObjectContent::Literal,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &KEY_RENAMES,
};

static CONVERSIONS: [NbtConversion; 2] = [
    NbtConversion {
        place: Place::Component(DataComponentType::Profile),
        convert: skin_patch,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::DebugStickState),
        convert: renamed_blocks,
    },
];

static WALK: KeyWalk<()> = KeyWalk::flat(
    |(), key| substitute_key(&KEY_SUBSTITUTES, key),
    SoundRule::of(
        Schema::of(PROTOCOL_1_21_7),
        0,
        ListSounds::PerString,
        SoundIdKey::Skip,
    ),
);

pub(crate) fn compound_keys(compound: &mut NbtCompound) -> u64 {
    let mut degraded = u64::from(literal_object(compound));
    apply_block_rules(compound, &BLOCK_RULES);
    for (name, child) in &mut compound.child_tags {
        if name == COMPONENTS
            && let NbtTag::Compound(components) = child
        {
            degraded = degraded.saturating_add(debug_stick(components));
        }
        degraded = degraded.saturating_add(WALK.child(name, child, &mut compound_keys));
    }
    degraded
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    WALK.tag(tag, (), &mut compound_keys)
}

fn debug_stick(components: &mut NbtCompound) -> u64 {
    components
        .child_tags
        .iter_mut()
        .filter(|(key, _)| full_key(key) == DEBUG_STICK_STATE)
        .fold(0, |lost, (_, state)| {
            renamed_blocks(Direction::Down, state);
            lost.saturating_add(filter_debug_stick(
                &KEY_SUBSTITUTES,
                &BLOCK_RULES,
                Direction::Down,
                state,
                |_, _| {},
            ))
        })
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

fn skin_patch(hop: Direction, profile: &mut NbtTag) -> Step {
    let NbtTag::Compound(profile) = profile else {
        return Step::Kept;
    };
    if hop == Direction::Up || !remove_skin(profile) {
        return Step::Kept;
    }
    Step::Changed { lost: 1 }
}

fn remove_skin(profile: &mut NbtCompound) -> bool {
    let listed = profile.child_tags.len();
    profile
        .child_tags
        .retain(|(key, _)| !SKIN_PATCH.contains(&key.as_str()));
    profile.child_tags.len() != listed
}

fn renamed_blocks(hop: Direction, state: &mut NbtTag) -> Step {
    let NbtTag::Compound(state) = state else {
        return Step::Kept;
    };
    let mut step = Step::Kept;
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
            step = Step::Changed { lost: 0 };
        }
    }
    step
}
