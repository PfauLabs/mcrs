use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    NbtConversion, NbtRules, ObjectContent, Place, Side, Step, TextForm, substitute_key,
};

use crate::body::{self, ATLASES, WALK};
use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const ID: &str = "id";
const ENTITY_DATA: &str = "entity_data";

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_9),
    down_source: Side::Older,
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Nbt,
    finish: None,
    conversions: &CONVERSIONS,
    uuid: None,
    atlases: &ATLASES,
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &[],
};

static CONVERSIONS: [NbtConversion; 4] = [
    NbtConversion {
        place: Place::Component(DataComponentType::Consumable),
        convert: consumable,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::EntityData),
        convert: entity_id,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::BlockEntityData),
        convert: named,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Bees),
        convert: entity_id,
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
        Direction::Down => Step::Changed {
            lost: keys(&HOVERS, value),
        },
    }
}

fn entity_id(hop: Direction, value: &mut NbtTag) -> Step {
    match hop {
        Direction::Up => Step::Kept,
        Direction::Down => {
            substitute_ids(value);
            Step::Changed { lost: 0 }
        }
    }
}

fn substitute_ids(tag: &mut NbtTag) {
    match tag {
        NbtTag::List(occupants) => occupants.iter_mut().for_each(substitute_ids),
        NbtTag::Compound(compound) => {
            for (name, child) in &mut compound.child_tags {
                match child {
                    NbtTag::String(id) if name == ID => substitute_key(&KEY_SUBSTITUTES, id),
                    child if name == ENTITY_DATA => substitute_ids(child),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn keys(hovers: &NbtRules, tag: &mut NbtTag) -> u64 {
    WALK.tag(hovers, tag, ())
}
