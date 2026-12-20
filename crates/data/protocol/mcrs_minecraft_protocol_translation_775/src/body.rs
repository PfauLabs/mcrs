use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_text::field_name::COMPONENTS;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::any_uuid;
use mcrs_minecraft_protocol_translation_rules::{
    ComponentDefaults, HoverItem, Hovers, ObjectContent, apply_block_rules, child_mut, direct_sound,
};
use mcrs_minecraft_protocol_translation_rules::{source_only_sound, substitute_key};

use crate::data::{BLOCK_RULES, HOVER_DEFAULTS, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use mcrs_minecraft_attribute_key::attribute_keys::{ATTRIBUTE_775, ATTRIBUTE_776};
use mcrs_minecraft_block_key::block_entity_type_keys::{
    BLOCK_ENTITY_TYPE_775, BLOCK_ENTITY_TYPE_776,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_775, DATA_COMPONENT_TYPE_776,
};
use mcrs_minecraft_predicate_key::entity_sub_predicate_type_keys::{
    ENTITY_SUB_PREDICATE_TYPE_776, EntitySubPredicateType,
};

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
};

const DIMENSION_TYPE: &str = "minecraft:dimension_type";
const TEST_ENVIRONMENT: &str = "minecraft:test_environment";

const INFINIBURN: &str = "infiniburn";
const INFINIBURN_OVERWORLD: &str = "#minecraft:infiniburn_overworld";

const TYPE: &str = "type";
const DIFFICULTY: &str = "minecraft:difficulty";
const ALL_OF: &str = "minecraft:all_of";
const DEFINITIONS: &str = "definitions";

const SOUND_ID: &str = "sound_id";
const PREDICATES: &str = "predicates";
const REMOVED: char = '!';
const ATTRIBUTE_MODIFIERS: &str = "minecraft:attribute_modifiers";
const BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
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
    keys(body)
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

pub(crate) fn compound_keys(compound: &mut NbtCompound) -> u64 {
    if is_entity_predicate(compound) {
        entity_predicate(compound);
    }
    apply_block_rules(compound, &BLOCK_RULES);
    let mut dropped = 0u64;
    for (name, child) in &mut compound.child_tags {
        match child {
            NbtTag::Compound(components) if name == COMPONENTS => {
                dropped = dropped
                    .saturating_add(components_down(components, |key| !key.starts_with(REMOVED)));
            }
            NbtTag::Compound(predicates) if name == PREDICATES => {
                dropped = dropped.saturating_add(predicates_down(predicates));
            }
            _ => {}
        }
        let nested = match child {
            NbtTag::String(_) if name == SOUND_ID => 0,
            NbtTag::String(key) if source_only_sound(&SOURCE_ONLY_SOUNDS, key) => {
                *child = direct_sound(core::mem::take(key));
                0
            }
            NbtTag::String(key) => {
                substitute_key(&KEY_SUBSTITUTES, key);
                0
            }
            _ => keys(child),
        };
        dropped = dropped.saturating_add(nested);
    }
    dropped
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => compound_keys(compound),
        NbtTag::List(list) => {
            let direct = list
                .iter()
                .any(|child| matches!(child, NbtTag::String(key) if source_only_sound(&SOURCE_ONLY_SOUNDS, key)));
            let mut dropped = 0u64;
            for child in list {
                match child {
                    NbtTag::String(key) if direct => {
                        substitute_key(&KEY_SUBSTITUTES, key);
                        *child = direct_sound(core::mem::take(key));
                    }
                    NbtTag::String(key) => substitute_key(&KEY_SUBSTITUTES, key),
                    _ => dropped = dropped.saturating_add(keys(child)),
                }
            }
            dropped
        }
        NbtTag::String(key) => {
            substitute_key(&KEY_SUBSTITUTES, key);
            0
        }
        _ => 0,
    }
}

fn hover_item(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, hover_components)
}

fn hover_components(item: &str, components: &mut NbtCompound) -> u64 {
    components_down(components, |key| {
        ComponentDefaults::counted(&HOVER_DEFAULTS, item, key)
    })
    .saturating_add(compound_keys(components))
}

fn components_down(components: &mut NbtCompound, counted: impl Fn(&str) -> bool) -> u64 {
    let mut dropped = 0u64;
    components.child_tags.retain(|(key, value)| {
        let kept = match key.strip_prefix(REMOVED) {
            Some(removed) => !source_only(
                DATA_COMPONENT_TYPE_776.names(),
                DATA_COMPONENT_TYPE_775.names(),
                removed,
            ),
            None => {
                !source_only(
                    DATA_COMPONENT_TYPE_776.names(),
                    DATA_COMPONENT_TYPE_775.names(),
                    key,
                ) && !(key == BLOCK_ENTITY_DATA && source_only_block_entity(value))
            }
        };
        if !kept && counted(key) {
            dropped = dropped.saturating_add(1);
        }
        kept
    });
    for (key, value) in &mut components.child_tags {
        if let NbtTag::List(modifiers) = value
            && key == ATTRIBUTE_MODIFIERS
        {
            let listed = modifiers.len();
            modifiers.retain(|modifier| !source_only_attribute(modifier));
            let removed = listed.saturating_sub(modifiers.len());
            dropped = dropped.saturating_add(u64::try_from(removed).unwrap_or(u64::MAX));
        }
    }
    dropped
}

fn predicates_down(predicates: &mut NbtCompound) -> u64 {
    let listed = predicates.child_tags.len();
    predicates.child_tags.retain(|(key, _)| {
        !source_only(
            DATA_COMPONENT_TYPE_776.names(),
            DATA_COMPONENT_TYPE_775.names(),
            key,
        )
    });
    u64::try_from(listed.saturating_sub(predicates.child_tags.len())).unwrap_or(u64::MAX)
}

fn source_only_block_entity(data: &NbtTag) -> bool {
    matches!(data, NbtTag::Compound(data) if data.get_string(ID).is_some_and(|id| {
        source_only(BLOCK_ENTITY_TYPE_776.names(), BLOCK_ENTITY_TYPE_775.names(), id)
    }))
}

fn source_only_attribute(modifier: &NbtTag) -> bool {
    matches!(modifier, NbtTag::Compound(modifier) if modifier.get_string(TYPE).is_some_and(|kind| {
        source_only(ATTRIBUTE_776.names(), ATTRIBUTE_775.names(), kind)
    }))
}

fn source_only(newer: &[&str], older: &[&str], key: &str) -> bool {
    let named = |keys: &[&str]| {
        keys.iter().any(|known| {
            known.strip_prefix(NAMESPACE).unwrap_or(known)
                == key.strip_prefix(NAMESPACE).unwrap_or(key)
        })
    };
    named(newer) && !named(older)
}

fn part_index(key: &str) -> Option<usize> {
    if !key.starts_with(NAMESPACE) {
        return None;
    }
    let part = EntitySubPredicateType::read(key)?;
    ENTITY_SUB_PREDICATE_TYPE_776.id_u16(part).map(usize::from)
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
