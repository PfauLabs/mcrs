use alloc::string::ToString;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    NbtConversion, NbtRules, ObjectContent, Place, Step, apply_block_rules, same_key,
};

use crate::body::{self, ATLASES, WALK, predicates_down, substitute_atlas};
use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const ATLAS: &str = "atlas";
const PREDICATES: &str = "predicates";
const COMPONENTS: &str = "components";
const ID: &str = "id";
const LOCK: &str = "minecraft:lock";

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_9),
    keys: &KEY_SUBSTITUTES,
    item: None,
    conversions: &CONVERSIONS,
    uuid: None,
    atlases: &ATLASES,
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
};

static CONVERSIONS: [NbtConversion; 4] = [
    NbtConversion {
        place: Place::Component(DataComponentType::Consumable),
        convert: consumable,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::EntityData),
        convert: named,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::BlockEntityData),
        convert: named,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Bees),
        convert: named,
    },
];

fn consumable(hop: Direction, value: &mut NbtTag) -> Step {
    let changed = match hop {
        Direction::Down => body::animation(value),
        Direction::Up => body::animation_up(value),
    };
    if changed {
        Step::Changed { lost: 0 }
    } else {
        Step::Kept
    }
}

fn named(hop: Direction, value: &mut NbtTag) -> Step {
    match hop {
        Direction::Up => Step::Kept,
        Direction::Down => Step::compared(value, |value| keys(&HOVERS, value)),
    }
}

pub(crate) fn compound_keys(hovers: &NbtRules, compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    let id = compound.get_string(ID).unwrap_or_default().to_string();
    let mut degraded = 0u64;
    compound.child_tags.retain_mut(|(name, child)| {
        if same_key(LOCK, name) {
            let lost = hovers.lock(child);
            degraded = degraded.saturating_add(lost.unwrap_or(1));
            return lost.is_some();
        }
        if let NbtTag::Compound(components) = child
            && name == COMPONENTS
        {
            degraded = degraded.saturating_add(hovers.components(&id, components));
            return true;
        }
        if let NbtTag::Compound(predicates) = child
            && name == PREDICATES
        {
            degraded = degraded.saturating_add(predicates_down(hovers.layouts, predicates));
        }
        if let NbtTag::String(atlas) = child
            && name == ATLAS
        {
            substitute_atlas(atlas);
            return true;
        }
        degraded = degraded
            .saturating_add(WALK.child(name, child, &mut |inner| compound_keys(hovers, inner)));
        true
    });
    degraded
}

pub(crate) fn keys(hovers: &NbtRules, tag: &mut NbtTag) -> u64 {
    WALK.tag(tag, (), &mut |compound| compound_keys(hovers, compound))
}
