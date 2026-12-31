use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::{CompoundRef, NbtCompound, NbtTag, TagRef};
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
    if is_stack(compound.view()) {
        return stack(compound);
    }
    NBT_RULES.apply_blocks(compound, position);
    let fields = position.fields(compound.view());
    let mut lost = 0u64;
    for (name, child) in compound.iter_mut() {
        lost = lost.saturating_add(match name {
            name if TEXTS.contains(&name) => NBT_RULES.tree(Direction::Down, child),
            name => {
                let at = if position == Position::Entity && OLDER_ITEM_FIELDS.contains(&name) {
                    Position::Item
                } else {
                    fields(name, child.view())
                };
                NBT_RULES.body_field(name, child, at, &mut self::compound)
            }
        });
    }
    lost
}

fn is_stack(compound: CompoundRef<'_>) -> bool {
    let counted = matches!(
        compound.get(COUNT),
        Some(TagRef::Byte(_) | TagRef::Short(_) | TagRef::Int(_) | TagRef::Long(_))
    );
    let patched = matches!(compound.get(COMPONENTS), Some(TagRef::Compound(_)));
    (counted || patched)
        && PAIR.is_some_and(|pair| {
            compound
                .get_str(ID)
                .is_some_and(|item| component_form::item_id(pair.newer, &item).is_some())
        })
}

pub(crate) fn stack(stack: &mut NbtCompound) -> u64 {
    NBT_RULES
        .stack(Direction::Down, stack)
        .unwrap_or_else(|Refused| {
            stack.retain(|name, _| name != COMPONENTS);
            1
        })
}
