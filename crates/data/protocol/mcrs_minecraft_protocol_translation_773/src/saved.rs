use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    NbtRules, ObjectContent, Place, Refused, Side, TextForm, ValueRule,
};

use crate::body::{self, ATLASES, WALK};
use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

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
    reads: |_, _| false,
};

static CONVERSIONS: [ValueRule; 4] = [
    ValueRule {
        place: Place::Component(DataComponentType::Consumable),
        convert: consumable,
    },
    ValueRule {
        place: Place::Component(DataComponentType::EntityData),
        convert: named,
    },
    ValueRule {
        place: Place::Component(DataComponentType::BlockEntityData),
        convert: named,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Bees),
        convert: named,
    },
];

fn consumable(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    match hop {
        Direction::Down => body::animation(value),
        Direction::Up => body::animation_up(value),
    }
    Ok(0)
}

fn named(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    Ok(match hop {
        Direction::Up => HOVERS.up_forms(value),
        Direction::Down => keys(&HOVERS, value),
    })
}

pub(crate) fn keys(hovers: &NbtRules, tag: &mut NbtTag) -> u64 {
    WALK.tag(hovers, tag, ())
}
