use mcrs_minecraft_protocol::PROTOCOL_1_21_5;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, KeyWalk, ListSounds, NbtRules, ObjectContent, SoundIdKey, SoundRule,
    apply_block_rules, child_mut, drop_attribute_modifiers, drop_source_only_effects,
    filter_debug_stick, names_source_only_attribute, retain_counted, same_key, substitute_key,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const ATTRIBUTE_MODIFIERS: &str = "minecraft:attribute_modifiers";
const DEBUG_STICK_STATE: &str = "minecraft:debug_stick_state";
const LISTS_OF_TEXTS: [&str; 3] = ["minecraft:lore", "messages", "filtered_messages"];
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
const WRITTEN_BOOK: &str = "minecraft:written_book_content";
const KEPT: [&str; 5] = [
    "minecraft:custom_data",
    "minecraft:entity_data",
    "minecraft:block_entity_data",
    "minecraft:bucket_entity_data",
    "minecraft:bees",
];
const STRINGS_OF_TEXTS: [&str; 2] = ["translate", "fallback"];
const PAGES: &str = "pages";
const PAGE_TEXTS: [&str; 2] = ["raw", "filtered"];
const ENCHANTMENT: &str = "minecraft:enchantment";
const PREDICATES: &str = "predicates";

static WALK: KeyWalk<()> = KeyWalk::flat(
    |(), key| substitute_key(&KEY_SUBSTITUTES, key),
    SoundRule::of(
        Schema::of(PROTOCOL_1_21_5),
        0,
        ListSounds::PerString,
        SoundIdKey::Substitute,
    ),
);

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_5),
    keys: &KEY_SUBSTITUTES,
    item: Some(hover_item),
    conversions: &[],
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &["show_dialog", "custom"],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &[],
};

pub(crate) fn registry(registry: &str, body: &mut NbtTag) -> u64 {
    let lost = saved(body);
    if registry != ENCHANTMENT {
        return lost;
    }
    lost.saturating_add(drop_source_only_effects(HOVERS.layouts, body))
}

pub(crate) fn components(hovers: &NbtRules, compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    let mut lost = 0u64;
    for (name, child) in &mut compound.child_tags {
        lost = lost.saturating_add(component(hovers, name, child));
    }
    lost
}

fn component(hovers: &NbtRules, name: &str, child: &mut NbtTag) -> u64 {
    if KEPT.iter().any(|kept| same_key(kept, name)) || STRINGS_OF_TEXTS.contains(&name) {
        return 0;
    }
    if TEXTS.iter().any(|text| same_key(text, name)) {
        return hovers.tree(child);
    }
    if LISTS_OF_TEXTS.iter().any(|list| same_key(list, name)) {
        return texts(hovers, child);
    }
    if same_key(WRITTEN_BOOK, name)
        && let NbtTag::Compound(book) = child
    {
        return child_mut(book, PAGES).map_or(0, |pages| book_pages(hovers, pages));
    }
    if name == PREDICATES
        && let NbtTag::Compound(predicates) = child
    {
        let removed = retain_counted(&mut predicates.child_tags, |(key, value)| {
            !(same_key(ATTRIBUTE_MODIFIERS, key)
                && names_source_only_attribute(hovers.layouts, value))
        });
        return removed
            .saturating_add(WALK.child(name, child, &mut |inner| components(hovers, inner)));
    }
    if same_key(DEBUG_STICK_STATE, name) {
        return debug_stick(child);
    }
    let removed = if same_key(ATTRIBUTE_MODIFIERS, name) {
        drop_attribute_modifiers(hovers.layouts, child)
    } else {
        0
    };
    removed.saturating_add(WALK.child(name, child, &mut |inner| components(hovers, inner)))
}

fn texts(hovers: &NbtRules, list: &mut NbtTag) -> u64 {
    let NbtTag::List(texts) = list else {
        return 0;
    };
    texts
        .iter_mut()
        .fold(0u64, |lost, text| lost.saturating_add(hovers.tree(text)))
}

fn book_pages(hovers: &NbtRules, pages: &mut NbtTag) -> u64 {
    let mut lost = texts(hovers, pages);
    let NbtTag::List(pages) = pages else {
        return lost;
    };
    for page in pages {
        let NbtTag::Compound(page) = page else {
            continue;
        };
        for field in PAGE_TEXTS {
            if let Some(text) = child_mut(page, field) {
                lost = lost.saturating_add(hovers.tree(text));
            }
        }
    }
    lost
}

pub(crate) fn debug_stick(state: &mut NbtTag) -> u64 {
    filter_debug_stick(
        &KEY_SUBSTITUTES,
        &BLOCK_RULES,
        Direction::Down,
        state,
        |_, _| {},
    )
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    WALK.tag(tag, (), &mut |inner| components(&HOVERS, inner))
}

fn hover_item(hovers: &NbtRules, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |_, inner| components(hovers, inner))
}
