use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    ListSounds, NbtRules, Position, Refused, SoundIdKey, SoundRule, TextForm, remove_hovers,
};
use mcrs_minecraft_text::field_name::{COMPONENTS, ID};
use mcrs_minecraft_text::json_to_text;

use crate::component_form;
use crate::data::{BLOCK_RULES, KEY_RENAMES, KEY_SUBSTITUTES};
use crate::text;

const PAIR: Option<LayoutPair> = LayoutPair::above(PROTOCOL_1_21_4);
const TEXTS: [&str; 4] = ["description", "title", "author", "style"];
const COUNT: &str = "count";
const OLDER_ITEM_FIELDS: [&str; 4] = ["HandItems", "ArmorItems", "body_armor_item", "SaddleItem"];
const TEXT_COMPONENTS: [DataComponentType; 4] = [
    DataComponentType::CustomName,
    DataComponentType::ItemName,
    DataComponentType::Lore,
    DataComponentType::WrittenBookContent,
];

pub(crate) static NBT_RULES: NbtRules = NbtRules {
    layouts: PAIR,
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Json {
        components: &TEXT_COMPONENTS,
        read_json: from_json,
    },
    stack: Some(component_form::tooltip),
    conversions: &component_form::CONVERSIONS,
    events: Some(text::events),
    blocks: &BLOCK_RULES,
    key_renames: &KEY_RENAMES,
    sound: Some(SoundRule {
        degraded: 0,
        lists: ListSounds::PerString,
        sound_id: SoundIdKey::Substitute,
    }),
    ..NbtRules::EMPTY
};

fn from_json(text: &mut NbtTag) -> u64 {
    let NbtTag::String(json) = text else {
        return 0;
    };
    let parsed = json_to_text(json).filter(|tag| {
        matches!(
            tag,
            NbtTag::String(_) | NbtTag::Compound(_) | NbtTag::List(_)
        )
    });
    let Some(parsed) = parsed else {
        return 1;
    };
    *text = parsed;
    remove_hovers(text, text::OLDER_HOVER_EVENT);
    NBT_RULES.tree(Direction::Up, text)
}

pub(crate) fn json(text: &mut NbtTag) -> u64 {
    NBT_RULES.json(text).unwrap_or(1)
}

pub(crate) fn compound(compound: &mut NbtCompound, position: Position) -> u64 {
    if is_stack(compound) {
        return stack(compound);
    }
    NBT_RULES.apply_blocks(compound, position);
    let fields = position.fields(compound);
    let mut lost = 0u64;
    for (name, child) in &mut compound.child_tags {
        lost = lost.saturating_add(match name.as_str() {
            name if TEXTS.contains(&name) => NBT_RULES.tree(Direction::Down, child),
            name => {
                let at = if position == Position::Entity && OLDER_ITEM_FIELDS.contains(&name) {
                    Position::Item
                } else {
                    fields(name, child)
                };
                NBT_RULES.body_field(name, child, at, &mut self::compound)
            }
        });
    }
    lost
}

fn is_stack(compound: &NbtCompound) -> bool {
    let counted = matches!(
        compound.get(COUNT),
        Some(NbtTag::Byte(_) | NbtTag::Short(_) | NbtTag::Int(_) | NbtTag::Long(_))
    );
    let patched = matches!(compound.get(COMPONENTS), Some(NbtTag::Compound(_)));
    (counted || patched)
        && PAIR.is_some_and(|pair| {
            compound
                .get_string(ID)
                .is_some_and(|item| component_form::item_id(pair.newer, item).is_some())
        })
}

pub(crate) fn stack(stack: &mut NbtCompound) -> u64 {
    NBT_RULES
        .stack(Direction::Down, stack)
        .unwrap_or_else(|Refused| {
            stack.child_tags.retain(|(name, _)| name != COMPONENTS);
            1
        })
}
