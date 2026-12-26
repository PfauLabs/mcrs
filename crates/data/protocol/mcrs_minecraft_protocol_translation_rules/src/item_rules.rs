use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair};

use crate::chunk::{child_mut, retain_counted};

const NAMESPACE: &str = "minecraft:";
const REMOVED: char = '!';
const ATTRIBUTE: &str = "attribute";
const EFFECTS: &str = "effects";
const TYPE: &str = "type";
const EFFECT_TYPES: [KeyTable; 4] = [
    KeyTable::EnchantmentEntityEffectType,
    KeyTable::EnchantmentLocationBasedEffectType,
    KeyTable::EnchantmentLevelBasedValueType,
    KeyTable::EnchantmentValueEffectType,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting<'a> {
    Defaults(&'a str),
    Present,
}

#[must_use]
pub fn source_only_in(layouts: Option<LayoutPair>, table: KeyTable, key: &str) -> bool {
    let Some(pair) = layouts else {
        return false;
    };
    let (Some(newer), Some(older)) = (pair.newer.keys(table), pair.older.keys(table)) else {
        return false;
    };
    source_only(newer, older, key)
}

fn source_only(newer: &[&str], older: &[&str], key: &str) -> bool {
    let named = |keys: &[&str]| keys.iter().any(|known| same_key(known, key));
    named(newer) && !named(older)
}

#[must_use]
pub fn source_only_component(layouts: Option<LayoutPair>, key: &str) -> bool {
    let Some(pair) = layouts else {
        return false;
    };
    let Some(component) = DataComponentType::read(key) else {
        return false;
    };
    let older_lacks = pair
        .older
        .data_component_types
        .is_some_and(|order| order.id(component).is_none());
    let newer_has = pair
        .newer
        .data_component_types
        .is_none_or(|order| order.id(component).is_some());
    older_lacks && newer_has
}

#[must_use]
pub fn default_counted(layouts: Option<LayoutPair>, item: &str, key: &str) -> bool {
    layouts
        .and_then(|pair| pair.older.component_defaults)
        .is_some_and(|defaults| defaults.counted(item, key))
}

pub fn components_down(
    layouts: Option<LayoutPair>,
    counting: Counting<'_>,
    components: &mut NbtCompound,
    mut keep: impl FnMut(&str, &mut NbtTag) -> bool,
) -> u64 {
    let mut dropped = 0u64;
    components.child_tags.retain_mut(|(key, value)| {
        let kept = match key.strip_prefix(REMOVED) {
            Some(removed) => !source_only_component(layouts, removed),
            None => !source_only_component(layouts, key) && keep(key, value),
        };
        let counted = match counting {
            Counting::Present => !key.starts_with(REMOVED),
            Counting::Defaults(item) => default_counted(layouts, item, key),
        };
        if !kept && counted {
            dropped = dropped.saturating_add(1);
        }
        kept
    });
    dropped
}

pub fn drop_source_only_effects(layouts: Option<LayoutPair>, body: &mut NbtTag) -> u64 {
    let component =
        |name: &str| source_only_in(layouts, KeyTable::EnchantmentEffectComponentType, name);
    drop_effects(body, component, |field, value| match field {
        TYPE => EFFECT_TYPES
            .into_iter()
            .any(|table| source_only_in(layouts, table, value)),
        ATTRIBUTE => source_only_in(layouts, KeyTable::Attribute, value),
        _ => false,
    })
}

pub fn drop_effects(
    body: &mut NbtTag,
    component: impl Fn(&str) -> bool,
    source_only: impl Fn(&str, &str) -> bool,
) -> u64 {
    let NbtTag::Compound(root) = body else {
        return 0;
    };
    let Some(NbtTag::Compound(effects)) = child_mut(root, EFFECTS) else {
        return 0;
    };
    let mut removed = 0u64;
    effects.child_tags.retain_mut(|(name, value)| {
        if component(name) {
            removed = removed.saturating_add(1);
            return false;
        }
        if let NbtTag::List(parts) = value {
            let lost = retain_counted(parts, |part| !names_any(part, &source_only));
            removed = removed.saturating_add(lost);
            return true;
        }
        if names_any(value, &source_only) {
            removed = removed.saturating_add(1);
            return false;
        }
        true
    });
    removed
}

fn names_any(tag: &NbtTag, named: &impl Fn(&str, &str) -> bool) -> bool {
    match tag {
        NbtTag::Compound(compound) => compound.child_tags.iter().any(|(field, child)| {
            holds(child, &|key| named(field, key)) || names_any(child, named)
        }),
        NbtTag::List(list) => list.iter().any(|child| names_any(child, named)),
        _ => false,
    }
}

fn holds(value: &NbtTag, named: &impl Fn(&str) -> bool) -> bool {
    match value {
        NbtTag::String(key) => named(key),
        NbtTag::List(keys) => keys
            .iter()
            .any(|key| matches!(key, NbtTag::String(key) if named(key))),
        _ => false,
    }
}

pub fn drop_attribute_modifiers(layouts: Option<LayoutPair>, modifiers: &mut NbtTag) -> u64 {
    let NbtTag::List(modifiers) = modifiers else {
        return 0;
    };
    retain_counted(modifiers, |modifier| {
        !matches!(
            modifier,
            NbtTag::Compound(modifier) if modifier
                .get_string(TYPE)
                .is_some_and(|key| source_only_in(layouts, KeyTable::Attribute, key))
        )
    })
}

#[must_use]
pub fn names_source_only_attribute(layouts: Option<LayoutPair>, tag: &NbtTag) -> bool {
    names_any(tag, &|field, key| {
        field == ATTRIBUTE && source_only_in(layouts, KeyTable::Attribute, key)
    })
}

#[must_use]
pub fn keeps_member(layouts: Option<LayoutPair>, table: NameTable, member: &NbtTag) -> bool {
    let NbtTag::String(key) = member else {
        return true;
    };
    table != NameTable::Attribute || !source_only_in(layouts, KeyTable::Attribute, key)
}

#[must_use]
pub fn same_key(known: &str, key: &str) -> bool {
    known.strip_prefix(NAMESPACE).unwrap_or(known) == key.strip_prefix(NAMESPACE).unwrap_or(key)
}
