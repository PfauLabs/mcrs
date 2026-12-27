use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_protocol::PROTOCOL_26_1;
use mcrs_minecraft_protocol::nbt::WireString;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::{
    CompoundWalk, KeyWalk, ListSounds, NbtConversion, NbtRules, ObjectContent, Place, Side,
    SoundIdKey, SoundRule, Step, TextForm, attribute_modifiers_step, child_mut,
    drop_source_only_effects, keeps_member, retain_counted, same_key,
};
use mcrs_minecraft_protocol_translation_rules::{source_only_in, substitute_key};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};
use mcrs_minecraft_predicate_key::entity_sub_predicate_type_keys::EntitySubPredicateType;
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair};
use mcrs_minecraft_protocol_translation_rules::source_only_component;

pub(crate) static WALK: CompoundWalk<()> = CompoundWalk {
    keys: KeyWalk::flat(
        |(), key| substitute_key(&KEY_SUBSTITUTES, key),
        SoundRule::of(
            Schema::of(PROTOCOL_26_1),
            0,
            ListSounds::AnyDirectsAll,
            SoundIdKey::Skip,
        ),
    ),
    reshape: reshape_entity_predicate,
    field: |_, _, _| None,
    predicates: predicates_down,
};

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_26_1),
    down_source: Side::Older,
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Nbt,
    finish: None,
    conversions: &CONVERSIONS,
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &[],
    reads: read_names,
};

static CONVERSIONS: [NbtConversion; 4] = [
    NbtConversion {
        place: Place::Component(DataComponentType::AttributeModifiers),
        convert: |hop, value| attribute_modifiers_step(HOVERS.layouts, hop, value),
    },
    NbtConversion {
        place: Place::Component(DataComponentType::EntityData),
        convert: nbt_data,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::BlockEntityData),
        convert: block_entity_data,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Bees),
        convert: nbt_data,
    },
];

const DIMENSION_TYPE: &str = "minecraft:dimension_type";
const ENCHANTMENT: &str = "minecraft:enchantment";
const TEST_ENVIRONMENT: &str = "minecraft:test_environment";

const INFINIBURN: &str = "infiniburn";
const INFINIBURN_OVERWORLD: &str = "#minecraft:infiniburn_overworld";

const TYPE: &str = "type";
const DIFFICULTY: &str = "minecraft:difficulty";
const ALL_OF: &str = "minecraft:all_of";
const DEFINITIONS: &str = "definitions";

const ATTRIBUTE: &str = "attribute";
const ATTRIBUTE_MODIFIERS: &str = "minecraft:attribute_modifiers";
const ID: &str = "id";

const NAMESPACE: &str = "minecraft:";
const ENTITY_TYPE: &str = "entity_type";
const ENTITY_TAGS: &str = "entity_tags";
const TYPE_SPECIFIC: &str = "type_specific";
const CUBE_MOB: &str = "cube_mob";
const SLIME: &str = "slime";

pub(crate) fn down(registry: &str, body: &mut NbtTag) -> u64 {
    match registry {
        DIMENSION_TYPE => infiniburn(body),
        TEST_ENVIRONMENT => difficulty(body),
        _ => {}
    }
    let dropped = keys(body);
    if registry != ENCHANTMENT {
        return dropped;
    }
    dropped.saturating_add(drop_source_only_effects(HOVERS.layouts, body))
}

fn infiniburn(body: &mut NbtTag) {
    let NbtTag::Compound(root) = body else {
        return;
    };
    let Some(value) = child_mut(root, INFINIBURN) else {
        return;
    };
    if matches!(value, NbtTag::String(tag) if tag.starts_with('#')) {
        return;
    }
    *value = NbtTag::String(INFINIBURN_OVERWORLD.to_string());
}

fn difficulty(tag: &mut NbtTag) {
    match tag {
        NbtTag::Compound(compound) if compound.get_string(TYPE) == Some(DIFFICULTY) => {
            let mut all_of = NbtCompound::new();
            all_of.put_string(TYPE, ALL_OF.to_string());
            all_of.put_list(DEFINITIONS, Vec::new());
            *compound = all_of;
        }
        NbtTag::Compound(compound) => {
            for (_, child) in &mut compound.child_tags {
                difficulty(child);
            }
        }
        NbtTag::List(list) => list.iter_mut().for_each(difficulty),
        _ => {}
    }
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    WALK.tag(&HOVERS, tag, ())
}

fn nbt_data(hop: Direction, value: &mut NbtTag) -> Step {
    match hop {
        Direction::Up => HOVERS.up_step(value),
        Direction::Down => Step::Changed { lost: keys(value) },
    }
}

fn block_entity_data(hop: Direction, value: &mut NbtTag) -> Step {
    if hop == Direction::Down && source_only_block_entity(value) {
        Step::Removed
    } else {
        nbt_data(hop, value)
    }
}

fn predicates_down(rules: &NbtRules, predicates: &mut NbtCompound) -> u64 {
    let mut dropped = retain_counted(&mut predicates.child_tags, |(key, _)| {
        !source_only_component(rules.layouts, key)
    });
    for (key, predicate) in &mut predicates.child_tags {
        if same_key(ATTRIBUTE_MODIFIERS, key) {
            dropped = dropped.saturating_add(attribute_sets(predicate));
        }
    }
    dropped
}

fn attribute_sets(tag: &mut NbtTag) -> u64 {
    let kept = |member: &NbtTag| keeps_member(HOVERS.layouts, NameTable::Attribute, member);
    match tag {
        NbtTag::Compound(compound) => {
            let mut dropped = 0u64;
            for (field, child) in &mut compound.child_tags {
                dropped = dropped.saturating_add(match child {
                    NbtTag::List(members) if field == ATTRIBUTE => {
                        retain_counted(members, |member| kept(member))
                    }
                    NbtTag::String(_) if field == ATTRIBUTE && !kept(child) => {
                        *child = NbtTag::List(Vec::new());
                        1
                    }
                    _ => attribute_sets(child),
                });
            }
            dropped
        }
        NbtTag::List(list) => list.iter_mut().fold(0u64, |dropped, child| {
            dropped.saturating_add(attribute_sets(child))
        }),
        _ => 0,
    }
}

fn source_only_block_entity(data: &NbtTag) -> bool {
    matches!(data, NbtTag::Compound(data) if data.get_string(ID).is_some_and(|id| {
        source_only_in(
            HOVERS.layouts,
            KeyTable::BlockEntityType,
            id,
        )
    }))
}

fn part_index(key: &str) -> Option<usize> {
    if !key.starts_with(NAMESPACE) {
        return None;
    }
    let part = EntitySubPredicateType::read(key)?;
    HOVERS
        .layouts?
        .newer
        .entity_sub_predicate_types?
        .id_u16(part)
        .map(usize::from)
}

fn reshape_entity_predicate(compound: &mut NbtCompound, _: &mut ()) {
    if is_entity_predicate(compound) {
        entity_predicate(compound);
    }
}

fn is_entity_predicate(compound: &NbtCompound) -> bool {
    !compound.child_tags.is_empty()
        && compound
            .child_tags
            .iter()
            .all(|(key, _)| part_index(key).is_some())
}

fn entity_predicate(compound: &mut NbtCompound) {
    let parts = core::mem::take(&mut compound.child_tags);
    let mut type_specific: Option<(usize, NbtTag)> = None;
    for (key, value) in parts {
        let Some(path) = key.strip_prefix(NAMESPACE) else {
            continue;
        };
        if path == ENTITY_TAGS {
            continue;
        }
        if path == ENTITY_TYPE {
            compound.put(TYPE, value);
            continue;
        }
        let Some(kind) = path
            .strip_prefix(TYPE_SPECIFIC)
            .and_then(|rest| rest.strip_prefix('/'))
        else {
            compound.put(path, value);
            continue;
        };
        let Some(index) = part_index(&key) else {
            continue;
        };
        if type_specific
            .as_ref()
            .is_some_and(|(kept, _)| *kept < index)
        {
            continue;
        }
        let kind = if kind == CUBE_MOB { SLIME } else { kind };
        let mut part = match value {
            NbtTag::Compound(part) => part,
            _ => NbtCompound::new(),
        };
        part.put_string(TYPE, format!("{NAMESPACE}{kind}"));
        type_specific = Some((index, NbtTag::Compound(part)));
    }
    if let Some((_, part)) = type_specific {
        compound.put(TYPE_SPECIFIC, part);
    }
}

fn read_names(hop: Direction, string: WireString<'_>) -> bool {
    hop == Direction::Down
        && match string {
            WireString::Key(key) => {
                core::str::from_utf8(key).is_ok_and(|key| part_index(key).is_some())
            }
            WireString::Value(value) => core::str::from_utf8(value).is_ok_and(|value| {
                source_only_in(HOVERS.layouts, KeyTable::BlockEntityType, value)
            }),
        }
}
