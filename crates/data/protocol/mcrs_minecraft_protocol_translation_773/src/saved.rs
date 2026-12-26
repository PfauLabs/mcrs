use alloc::string::ToString;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;
use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    NbtConversion, NbtRules, ObjectContent, Step, WalkedNbt, apply_block_rules, same_key,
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
    saved_forms: None,
    events: None,
};

static CONVERSIONS: [NbtConversion; 4] = [
    NbtConversion {
        component: DataComponentType::Consumable,
        convert: consumable,
    },
    NbtConversion {
        component: DataComponentType::EntityData,
        convert: named,
    },
    NbtConversion {
        component: DataComponentType::BlockEntityData,
        convert: named,
    },
    NbtConversion {
        component: DataComponentType::Bees,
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
    if hop == Direction::Up {
        return Step::Kept;
    }
    let before = value.clone();
    let lost = keys(&HOVERS, value);
    if *value == before {
        Step::Kept
    } else {
        Step::Changed { lost }
    }
}

pub(crate) fn compound_keys(hovers: &NbtRules, compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    let id = compound.get_string(ID).unwrap_or_default().to_string();
    let mut degraded = 0u64;
    compound.child_tags.retain_mut(|(name, child)| {
        if same_key(LOCK, name) {
            let lost = lock_down(hovers, child);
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

fn lock_down(hovers: &NbtRules, lock: &mut NbtTag) -> Option<u64> {
    let root = hovers
        .layouts?
        .older
        .stacks
        .root_node(ITEM_PREDICATE_ROOT)?;
    let tag = core::mem::replace(lock, NbtTag::End);
    match hovers.saved_nbt(Direction::Down, root, tag.clone()) {
        Ok(WalkedNbt::Kept) => {
            *lock = tag;
            Some(0)
        }
        Ok(WalkedNbt::Changed { tag, lost }) => {
            *lock = tag;
            Some(lost)
        }
        Ok(WalkedNbt::Removed) | Err(_) => None,
    }
}

pub(crate) fn keys(hovers: &NbtRules, tag: &mut NbtTag) -> u64 {
    WALK.tag(tag, (), &mut |compound| compound_keys(hovers, compound))
}
