use alloc::string::ToString;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    AtlasSubstitute, ListSounds, NbtRules, Place, Refused, SoundIdKey, SoundRule, TypedData,
    ValueRule, child_mut,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

pub(crate) static ATLASES: [AtlasSubstitute; 1] = [AtlasSubstitute {
    atlas: "minecraft:items",
    substitute: "minecraft:blocks",
}];

const ANIMATION: &str = "animation";
const SPEAR_ANIMATIONS: [&str; 2] = ["trident", "spear"];
const SPEAR: &str = "spear";
const TRIDENT: &str = "trident";

fn animation(consumable: &mut NbtTag) {
    rename_animation(consumable, &SPEAR_ANIMATIONS, SPEAR);
}

fn animation_up(consumable: &mut NbtTag) {
    rename_animation(consumable, &[SPEAR], TRIDENT);
}

fn rename_animation(consumable: &mut NbtTag, names: &[&str], renamed: &str) {
    let NbtTag::Compound(consumable) = consumable else {
        return;
    };
    let Some(NbtTag::String(name)) = child_mut(consumable, ANIMATION) else {
        return;
    };
    if names.contains(&name.as_str()) {
        *name = renamed.to_string();
    }
}

pub(crate) static NBT_RULES: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_9),
    keys: &KEY_SUBSTITUTES,
    conversions: &CONVERSIONS,
    atlases: &ATLASES,
    blocks: &BLOCK_RULES,
    sound: Some(SoundRule {
        degraded: 1,
        lists: ListSounds::PerString,
        sound_id: SoundIdKey::Skip,
    }),
    typed: TypedData::Walked,
    ..NbtRules::EMPTY
};

static CONVERSIONS: [ValueRule; 1] = [ValueRule {
    place: Place::Component(DataComponentType::Consumable),
    convert: consumable,
}];

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    NBT_RULES.saved_data(Direction::Down, tag)
}

fn consumable(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    match hop {
        Direction::Down => animation(value),
        Direction::Up => animation_up(value),
    }
    Ok(0)
}
