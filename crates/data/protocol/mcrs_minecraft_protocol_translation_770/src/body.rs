use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_5;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};
use mcrs_minecraft_protocol_translation_rules::{
    CompoundWalk, KeyWalk, ListSounds, NbtConversion, NbtRules, ObjectContent, Place, SoundIdKey,
    SoundRule, Step, TextForm, child_mut, drop_attribute_modifiers, drop_source_only_effects,
    names_source_only_attribute, retain_counted, same_key, substitute_key,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const ATTRIBUTE_MODIFIERS: &str = "minecraft:attribute_modifiers";
const SHEARING_SOUND: &str = "shearing_sound";
const LISTS_OF_TEXTS: [&str; 2] = ["messages", "filtered_messages"];
const TEXTS: [&str; 10] = [
    "minecraft:custom_name",
    "minecraft:item_name",
    "CustomName",
    "description",
    "title",
    "author",
    "style",
    "LastOutput",
    "error_message",
    "text",
];
const KEPT: [&str; 5] = [
    "minecraft:custom_data",
    "minecraft:entity_data",
    "minecraft:block_entity_data",
    "minecraft:bucket_entity_data",
    "minecraft:bees",
];
const STRINGS_OF_TEXTS: [&str; 2] = ["translate", "fallback"];
const ENCHANTMENT: &str = "minecraft:enchantment";

static WALK: CompoundWalk<()> = CompoundWalk {
    keys: KeyWalk::flat(
        |(), key| substitute_key(&KEY_SUBSTITUTES, key),
        SoundRule::of(
            Schema::of(PROTOCOL_1_21_5),
            0,
            ListSounds::PerString,
            SoundIdKey::Substitute,
        ),
    ),
    reshape: |_, _| {},
    field,
    predicates: attribute_predicates,
};

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_5),
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Nbt,
    finish: None,
    conversions: &CONVERSIONS,
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &["show_dialog", "custom"],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &[],
};

static CONVERSIONS: [NbtConversion; 3] = [
    NbtConversion {
        place: Place::Component(DataComponentType::AttributeModifiers),
        convert: attribute_modifiers,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Equippable),
        convert: shearing_sound,
    },
    NbtConversion {
        place: Place::Predicate(DataComponentPredicateType::AttributeModifiers),
        convert: attribute_predicate,
    },
];

pub(crate) fn registry(registry: &str, body: &mut NbtTag) -> u64 {
    let lost = saved(body);
    if registry != ENCHANTMENT {
        return lost;
    }
    lost.saturating_add(drop_source_only_effects(HOVERS.layouts, body))
}

fn field(hovers: &NbtRules, name: &str, child: &mut NbtTag) -> Option<u64> {
    if KEPT.iter().any(|kept| same_key(kept, name)) || STRINGS_OF_TEXTS.contains(&name) {
        return Some(0);
    }
    if TEXTS.iter().any(|text| same_key(text, name)) {
        return Some(hovers.tree(child));
    }
    if LISTS_OF_TEXTS.iter().any(|list| same_key(list, name)) {
        return Some(texts(hovers, child));
    }
    None
}

fn attribute_predicates(hovers: &NbtRules, predicates: &mut NbtCompound) -> u64 {
    retain_counted(&mut predicates.child_tags, |(key, value)| {
        !(same_key(ATTRIBUTE_MODIFIERS, key) && names_source_only_attribute(hovers.layouts, value))
    })
}

fn texts(hovers: &NbtRules, list: &mut NbtTag) -> u64 {
    let NbtTag::List(texts) = list else {
        return 0;
    };
    texts
        .iter_mut()
        .fold(0u64, |lost, text| lost.saturating_add(hovers.tree(text)))
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    WALK.tag(&HOVERS, tag, ())
}

fn attribute_predicate(hop: Direction, predicate: &mut NbtTag) -> Step {
    if hop == Direction::Down && names_source_only_attribute(HOVERS.layouts, predicate) {
        return Step::Removed;
    }
    Step::Kept
}

fn attribute_modifiers(hop: Direction, modifiers: &mut NbtTag) -> Step {
    if hop == Direction::Up {
        return Step::Kept;
    }
    match drop_attribute_modifiers(HOVERS.layouts, modifiers) {
        0 => Step::Kept,
        lost => Step::Changed { lost },
    }
}

fn shearing_sound(hop: Direction, equippable: &mut NbtTag) -> Step {
    let NbtTag::Compound(equippable) = equippable else {
        return Step::Kept;
    };
    let Some(sound) = child_mut(equippable, SHEARING_SOUND) else {
        return Step::Kept;
    };
    if hop == Direction::Up {
        return Step::Kept;
    }
    Step::compared(sound, |sound| {
        WALK.keys.child(SHEARING_SOUND, sound, &mut |inner| {
            WALK.compound(&HOVERS, inner)
        })
    })
}
