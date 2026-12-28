use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_5;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    BodyFields, ListSounds, NbtRules, Place, Refused, SoundIdKey, SoundRule, ValueRule,
    attribute_modifiers, child_mut, drop_source_only_effects, names_source_only_attribute,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const SHEARING_SOUND: &str = "shearing_sound";
const ENCHANTMENT: &str = "minecraft:enchantment";

pub(crate) static NBT_RULES: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_5),
    keys: &KEY_SUBSTITUTES,
    conversions: &CONVERSIONS,
    removed_clicks: &["show_dialog", "custom"],
    blocks: &BLOCK_RULES,
    sound: Some(SoundRule {
        degraded: 0,
        lists: ListSounds::PerString,
        sound_id: SoundIdKey::Substitute,
    }),
    bodies: BodyFields::TextsAndKeys,
    ..NbtRules::EMPTY
};

static CONVERSIONS: [ValueRule; 3] = [
    ValueRule {
        place: Place::Component(DataComponentType::AttributeModifiers),
        convert: |hop, value| attribute_modifiers(NBT_RULES.layouts, hop, value),
    },
    ValueRule {
        place: Place::Component(DataComponentType::Equippable),
        convert: shearing_sound,
    },
    ValueRule {
        place: Place::Predicate(DataComponentPredicateType::AttributeModifiers),
        convert: attribute_predicate,
    },
];

pub(crate) fn registry(registry: &str, body: &mut NbtTag) -> u64 {
    let lost = saved(body);
    if registry != ENCHANTMENT {
        return lost;
    }
    lost.saturating_add(drop_source_only_effects(NBT_RULES.layouts, body))
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    NBT_RULES.body(Direction::Down, tag)
}

fn attribute_predicate(hop: Direction, predicate: &mut NbtTag) -> Result<u64, Refused> {
    if hop == Direction::Down && names_source_only_attribute(NBT_RULES.layouts, predicate) {
        return Err(Refused);
    }
    Ok(0)
}

fn shearing_sound(hop: Direction, equippable: &mut NbtTag) -> Result<u64, Refused> {
    let NbtTag::Compound(equippable) = equippable else {
        return Ok(0);
    };
    let Some(sound) = child_mut(equippable, SHEARING_SOUND) else {
        return Ok(0);
    };
    if hop == Direction::Up {
        return Ok(0);
    }
    Ok(NBT_RULES.body_field(SHEARING_SOUND, sound, &mut |inner| {
        NBT_RULES.body_compound(inner)
    }))
}
