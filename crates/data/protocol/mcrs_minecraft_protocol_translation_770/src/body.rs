use mcrs_minecraft_protocol::PROTOCOL_1_21_5;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair};
use mcrs_minecraft_protocol_translation_core::{Schema, source_only_sound};
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, Hovers, KeyWalk, ListSounds, ObjectContent, SoundIdKey, SoundRule, any_uuid,
    apply_block_rules, child_mut, direct_sound, same_key, source_only_in, substitute_key,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const BLOCK: &str = "minecraft:block";
const ATTRIBUTE_MODIFIERS: &str = "minecraft:attribute_modifiers";
const DEBUG_STICK_STATE: &str = "minecraft:debug_stick_state";
const LISTS_OF_TEXTS: [&str; 3] = ["minecraft:lore", "messages", "filtered_messages"];
const TEXTS: [&str; 7] = [
    "minecraft:custom_name",
    "minecraft:item_name",
    "CustomName",
    "description",
    "title",
    "author",
    "style",
];
const WRITTEN_BOOK: &str = "minecraft:written_book_content";
const KEPT: [&str; 5] = [
    "minecraft:custom_data",
    "minecraft:entity_data",
    "minecraft:block_entity_data",
    "minecraft:bucket_entity_data",
    "minecraft:bees",
];
const STRINGS_OF_TEXTS: [&str; 3] = ["text", "translate", "fallback"];
const PAGES: &str = "pages";
const PAGE_TEXTS: [&str; 2] = ["raw", "filtered"];
const JUKEBOX_SONG: &str = "minecraft:jukebox_song";
const SOUND_EVENT: &str = "sound_event";
const SOUND_REGISTRY: &str = "minecraft:sound_event";
const PREDICATES: &str = "predicates";
const ATTRIBUTE: &str = "attribute";
const TYPE: &str = "type";

static WALK: KeyWalk<()> = KeyWalk::flat(
    |(), key| substitute_key(&KEY_SUBSTITUTES, key),
    SoundRule::of(
        Schema::of(PROTOCOL_1_21_5),
        0,
        ListSounds::PerString,
        SoundIdKey::Substitute,
    ),
);

pub(crate) static HOVERS: Hovers = Hovers {
    layouts: LayoutPair::above(PROTOCOL_1_21_5),
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &["show_dialog", "custom"],
    events: None,
};

pub(crate) fn registry(registry: &str, body: &mut NbtTag) -> u64 {
    if registry == JUKEBOX_SONG
        && let NbtTag::Compound(song) = body
        && let Some(sound) = child_mut(song, SOUND_EVENT)
        && matches!(sound, NbtTag::String(key) if direct(key))
        && let NbtTag::String(key) = core::mem::replace(sound, NbtTag::Byte(0))
    {
        *sound = direct_sound(key);
    }
    saved(body)
}

fn direct(key: &str) -> bool {
    let substituted = KEY_SUBSTITUTES
        .iter()
        .any(|row| row.registry == SOUND_REGISTRY && same_key(row.key, key));
    !substituted && Schema::of(PROTOCOL_1_21_5).is_some_and(|older| source_only_sound(older, key))
}

pub(crate) fn components(hovers: &Hovers, compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    let mut lost = 0u64;
    for (name, child) in &mut compound.child_tags {
        lost = lost.saturating_add(component(hovers, name, child));
    }
    lost
}

fn component(hovers: &Hovers, name: &str, child: &mut NbtTag) -> u64 {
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
        let before = predicates.child_tags.len();
        predicates.child_tags.retain(|(key, value)| {
            !(same_key(ATTRIBUTE_MODIFIERS, key) && names_source_only_attribute(value))
        });
        let removed =
            u64::try_from(before.saturating_sub(predicates.child_tags.len())).unwrap_or(u64::MAX);
        return removed
            .saturating_add(WALK.child(name, child, &mut |inner| components(hovers, inner)));
    }
    if same_key(DEBUG_STICK_STATE, name) {
        return debug_stick(child);
    }
    let removed = if same_key(ATTRIBUTE_MODIFIERS, name) {
        attribute_modifiers(hovers, child)
    } else {
        0
    };
    removed.saturating_add(WALK.child(name, child, &mut |inner| components(hovers, inner)))
}

fn texts(hovers: &Hovers, list: &mut NbtTag) -> u64 {
    let NbtTag::List(texts) = list else {
        return 0;
    };
    texts
        .iter_mut()
        .fold(0u64, |lost, text| lost.saturating_add(hovers.tree(text)))
}

fn book_pages(hovers: &Hovers, pages: &mut NbtTag) -> u64 {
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

fn attribute_modifiers(hovers: &Hovers, modifiers: &mut NbtTag) -> u64 {
    let NbtTag::List(modifiers) = modifiers else {
        return 0;
    };
    let before = modifiers.len();
    modifiers.retain(|modifier| {
        !matches!(
            modifier,
            NbtTag::Compound(modifier) if modifier
                .get_string(TYPE)
                .is_some_and(|key| source_only_in(hovers.layouts, KeyTable::Attribute, key))
        )
    });
    u64::try_from(before.saturating_sub(modifiers.len())).unwrap_or(u64::MAX)
}

pub(crate) fn names_source_only_attribute(tag: &NbtTag) -> bool {
    match tag {
        NbtTag::Compound(compound) => compound.child_tags.iter().any(|(name, child)| {
            (name == ATTRIBUTE && names_source_only(child)) || names_source_only_attribute(child)
        }),
        NbtTag::List(items) => items.iter().any(names_source_only_attribute),
        _ => false,
    }
}

fn names_source_only(value: &NbtTag) -> bool {
    match value {
        NbtTag::String(key) => source_only_in(HOVERS.layouts, KeyTable::Attribute, key),
        NbtTag::List(keys) => keys.iter().any(names_source_only),
        _ => false,
    }
}

pub(crate) fn debug_stick(state: &mut NbtTag) -> u64 {
    let NbtTag::Compound(state) = state else {
        return 0;
    };
    let before = state.child_tags.len();
    state.child_tags.retain(|(block, _)| {
        !KEY_SUBSTITUTES
            .iter()
            .any(|row| row.registry == BLOCK && same_key(row.key, block))
    });
    u64::try_from(before.saturating_sub(state.child_tags.len())).unwrap_or(u64::MAX)
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    WALK.tag(tag, (), &mut |inner| components(&HOVERS, inner))
}

fn hover_item(hovers: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |_, inner| components(hovers, inner))
}
