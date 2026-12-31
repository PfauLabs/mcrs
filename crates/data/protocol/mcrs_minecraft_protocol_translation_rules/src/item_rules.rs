use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::ITEM_PREDICATE_ROOT;
use mcrs_minecraft_item_shape::{NameIds, NameTable, Roots, Shape, ShapeTable};
use mcrs_minecraft_protocol::nbt::{NbtCompound, NbtTag, TagRef};
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair, Layouts};
use mcrs_minecraft_resource::ResourceLocation;

use crate::chunk::{bare_key, retain_counted, retain_entries};

const NAMESPACE: &str = "minecraft:";
const NAMESPACE_LEN: usize = NAMESPACE.len();
const REMOVED: char = '!';
const ATTRIBUTE: &str = "attribute";
const EFFECTS: &str = "effects";
const TIMELINE: &str = "minecraft:timeline";
const TRACKS: &str = "tracks";
const ATTRIBUTES: &str = "attributes";
const TYPE: &str = "type";
const EFFECT_TYPES: [KeyTable; 4] = [
    KeyTable::EnchantmentEntityEffectType,
    KeyTable::EnchantmentLocationBasedEffectType,
    KeyTable::EnchantmentLevelBasedValueType,
    KeyTable::EnchantmentValueEffectType,
];

#[must_use]
pub fn source_only_in(layouts: Option<LayoutPair>, table: KeyTable, key: &str) -> bool {
    let Some(pair) = layouts else {
        return false;
    };
    let keys = |layouts: &Layouts| layouts.keys(table).unwrap_or_default();
    source_only(keys(pair.newer), keys(pair.older), key)
}

fn source_only(newer: &[&str], older: &[&str], key: &str) -> bool {
    holds_key(newer, key) && !holds_key(older, key)
}

#[must_use]
pub(crate) fn source_only_component(layouts: Option<LayoutPair>, key: &str) -> bool {
    let Some(pair) = layouts else {
        return false;
    };
    let Some(component) = DataComponentType::read(key) else {
        return false;
    };
    pair.older.component_id(component).is_none() && pair.newer.component_id(component).is_some()
}

pub(crate) fn source_only_test(layouts: Option<LayoutPair>, key: &str) -> bool {
    let Some(pair) = layouts else {
        return false;
    };
    let named = |names: &[&str]| holds_key(names, key);
    if named(pair.older.data_component_predicate_types.names()) {
        return false;
    }
    if named(pair.newer.data_component_predicate_types.names()) {
        return true;
    }
    named(pair.newer.data_component_types.names())
        && !(takes_component_tests(pair.older.stacks)
            && named(pair.older.data_component_types.names()))
}

fn takes_component_tests(stacks: ShapeTable<'_>) -> bool {
    let Some(Shape::Record { fields, .. }) = stacks
        .root_node(ITEM_PREDICATE_ROOT)
        .and_then(|root| stacks.node(root))
    else {
        return false;
    };
    fields.iter().any(|field| {
        let shape = match stacks.node(field.shape) {
            Some(Shape::Optional(item)) => stacks.node(*item),
            shape => shape,
        };
        matches!(
            shape,
            Some(Shape::KeyedMap {
                roots: Roots::Predicate,
                ..
            })
        )
    })
}

fn default_counted(layouts: Option<LayoutPair>, item: &str, key: &str) -> bool {
    layouts
        .and_then(|pair| pair.older.component_defaults)
        .is_some_and(|defaults| defaults.counted(item, key))
}

pub(crate) fn components_down(
    layouts: Option<LayoutPair>,
    item: &str,
    components: &mut NbtCompound,
) -> u64 {
    let mut dropped = 0u64;
    components.retain(|key, _| {
        let removed = key.strip_prefix(REMOVED).unwrap_or(key);
        let kept = !source_only_component(layouts, removed);
        if !kept && default_counted(layouts, item, key) {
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

pub fn drop_source_only_attributes(layouts: Option<LayoutPair>, body: &mut NbtTag) -> u64 {
    let NbtTag::Compound(root) = body else {
        return 0;
    };
    let Some(NbtTag::Compound(attributes)) = root.get_mut(ATTRIBUTES) else {
        return 0;
    };
    retain_entries(attributes, |name, _| {
        !source_only_in(layouts, KeyTable::EnvironmentAttribute, name)
    })
}

pub fn drop_source_only_tracks(
    layouts: Option<LayoutPair>,
    registry: &str,
    body: &mut NbtTag,
) -> u64 {
    let NbtTag::Compound(root) = body else {
        return 0;
    };
    if registry != TIMELINE {
        return 0;
    }
    let Some(NbtTag::Compound(tracks)) = root.get_mut(TRACKS) else {
        return 0;
    };
    retain_entries(tracks, |name, _| {
        !source_only_in(layouts, KeyTable::EnvironmentAttribute, name)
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
    let Some(NbtTag::Compound(effects)) = root.get_mut(EFFECTS) else {
        return 0;
    };
    let mut removed = 0u64;
    effects.retain(|name, value| {
        if component(name) {
            removed = removed.saturating_add(1);
            return false;
        }
        if let NbtTag::List(parts) = value {
            let lost = retain_counted(parts.items_mut(), |part| {
                !names_any(part.view(), &source_only)
            });
            removed = removed.saturating_add(lost);
            return true;
        }
        if names_any(value.view(), &source_only) {
            removed = removed.saturating_add(1);
            return false;
        }
        true
    });
    removed
}

fn names_any(tag: TagRef<'_>, named: &impl Fn(&str, &str) -> bool) -> bool {
    match tag {
        TagRef::Compound(compound) => compound.iter().any(|(field, child)| {
            holds(child, &|key| named(&field.as_str(), key)) || names_any(child, named)
        }),
        TagRef::List(list) => list.iter().any(|child| names_any(child, named)),
        _ => false,
    }
}

fn holds(value: TagRef<'_>, named: &impl Fn(&str) -> bool) -> bool {
    match value {
        TagRef::String(key) => named(&key.as_str()),
        TagRef::List(keys) => keys
            .iter()
            .any(|key| matches!(key, TagRef::String(key) if named(&key.as_str()))),
        _ => false,
    }
}

#[must_use]
pub fn names_source_only_attribute(layouts: Option<LayoutPair>, tag: TagRef<'_>) -> bool {
    names_any(tag, &|field, key| {
        field == ATTRIBUTE && source_only_in(layouts, KeyTable::Attribute, key)
    })
}

#[must_use]
pub(crate) fn source_only_name(layouts: Option<LayoutPair>, table: NameTable, key: &str) -> bool {
    let Some((pair, key)) = layouts.zip(ResourceLocation::parse(key)) else {
        return false;
    };
    pair.older.names(table).is_some()
        && pair.older.id(table, key).is_none()
        && pair.newer.id(table, key).is_some()
}

fn holds_key(known: &[&str], key: &str) -> bool {
    let bare = bare_key(key.as_bytes()).len();
    known.iter().any(|known| {
        matches!(known.len().checked_sub(bare), Some(0 | NAMESPACE_LEN)) && same_key(known, key)
    })
}

#[must_use]
pub fn same_key(known: &str, key: &str) -> bool {
    bare_key(known.as_bytes()) == bare_key(key.as_bytes())
}
