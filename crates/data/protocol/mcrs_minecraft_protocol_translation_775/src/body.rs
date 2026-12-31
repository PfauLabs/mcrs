use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_26_1;
use mcrs_minecraft_protocol_translation_core::Direction;

use mcrs_minecraft_protocol::nbt::{CompoundRef, NbtCompound, NbtTag, TagRef};

use mcrs_minecraft_protocol_translation_rules::source_only_in;
use mcrs_minecraft_protocol_translation_rules::{
    FieldRule, ListSounds, NbtRules, Place, Refused, SoundIdKey, SoundRule, TypedData, ValueRule,
    drop_source_only_effects,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};
use mcrs_minecraft_predicate_key::entity_sub_predicate_type_keys::EntitySubPredicateType;
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair};

pub(crate) static NBT_RULES: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_26_1),
    keys: &KEY_SUBSTITUTES,
    conversions: &CONVERSIONS,
    blocks: &BLOCK_RULES,
    sound: Some(SoundRule {
        degraded: 0,
        lists: ListSounds::AnyDirectsAll,
        sound_id: SoundIdKey::Skip,
    }),
    typed: TypedData::Walked,
    ..NbtRules::EMPTY
};

static BODIES: NbtRules = NbtRules {
    fields: &[FieldRule {
        holds: |key| part_index(key).is_some(),
        convert: reshape_entity_predicate,
    }],
    typed: TypedData::WalkedBy(&NBT_RULES),
    ..NBT_RULES
};

static CONVERSIONS: [ValueRule; 1] = [ValueRule {
    place: Place::Component(DataComponentType::BlockEntityData),
    convert: block_entity_data,
}];

const DIMENSION_TYPE: &str = "minecraft:dimension_type";
const ENCHANTMENT: &str = "minecraft:enchantment";
const TEST_ENVIRONMENT: &str = "minecraft:test_environment";

const INFINIBURN: &str = "infiniburn";
const INFINIBURN_OVERWORLD: &str = "#minecraft:infiniburn_overworld";

const TYPE: &str = "type";
const DIFFICULTY: &str = "minecraft:difficulty";
const ALL_OF: &str = "minecraft:all_of";
const DEFINITIONS: &str = "definitions";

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
    let dropped = BODIES.body(Direction::Down, body);
    if registry != ENCHANTMENT {
        return dropped;
    }
    dropped.saturating_add(drop_source_only_effects(NBT_RULES.layouts, body))
}

fn infiniburn(body: &mut NbtTag) {
    let NbtTag::Compound(root) = body else {
        return;
    };
    let Some(value) = root.get_mut(INFINIBURN) else {
        return;
    };
    if matches!(value, NbtTag::String(tag) if tag.starts_with('#')) {
        return;
    }
    *value = NbtTag::from(INFINIBURN_OVERWORLD.to_string());
}

fn difficulty(tag: &mut NbtTag) {
    match tag {
        NbtTag::Compound(compound) if compound.get_str(TYPE).as_deref() == Some(DIFFICULTY) => {
            let mut all_of = NbtCompound::new();
            all_of.insert(TYPE, ALL_OF.to_string());
            all_of.insert(DEFINITIONS, NbtTag::List(Vec::new().into()));
            *compound = all_of;
        }
        NbtTag::Compound(compound) => {
            for (_, child) in compound.iter_mut() {
                difficulty(child);
            }
        }
        NbtTag::List(list) => list.items_mut().iter_mut().for_each(difficulty),
        _ => {}
    }
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    NBT_RULES.saved_data(Direction::Down, tag)
}

fn block_entity_data(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    if hop == Direction::Down && source_only_block_entity(value.view()) {
        Err(Refused)
    } else {
        Ok(0)
    }
}

fn source_only_block_entity(data: TagRef<'_>) -> bool {
    matches!(data, TagRef::Compound(data) if data.get_str(ID).is_some_and(|id| {
        source_only_in(
            NBT_RULES.layouts,
            KeyTable::BlockEntityType,
            &id,
        )
    }))
}

fn part_index(key: &str) -> Option<usize> {
    if !key.starts_with(NAMESPACE) {
        return None;
    }
    let part = EntitySubPredicateType::read(key)?;
    NBT_RULES
        .layouts?
        .newer
        .entity_sub_predicate_types?
        .id_u16(part)
        .map(usize::from)
}

fn reshape_entity_predicate(hop: Direction, compound: &mut NbtCompound) -> u64 {
    if hop == Direction::Down && is_entity_predicate(compound.view()) {
        entity_predicate(compound);
    }
    0
}

fn is_entity_predicate(compound: CompoundRef<'_>) -> bool {
    !compound.is_empty()
        && compound
            .iter()
            .all(|(key, _)| part_index(&key.as_str()).is_some())
}

fn entity_predicate(compound: &mut NbtCompound) {
    let parts = core::mem::take(compound);
    let mut type_specific: Option<(usize, NbtTag)> = None;
    for (key, value) in parts {
        let Some(path) = key.strip_prefix(NAMESPACE) else {
            continue;
        };
        if path == ENTITY_TAGS {
            continue;
        }
        if path == ENTITY_TYPE {
            compound.insert(TYPE, value);
            continue;
        }
        let Some(kind) = path
            .strip_prefix(TYPE_SPECIFIC)
            .and_then(|rest| rest.strip_prefix('/'))
        else {
            compound.insert(path, value);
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
        part.insert(TYPE, format!("{NAMESPACE}{kind}"));
        type_specific = Some((index, NbtTag::Compound(part)));
    }
    if let Some((_, part)) = type_specific {
        compound.insert(TYPE_SPECIFIC, part);
    }
}
