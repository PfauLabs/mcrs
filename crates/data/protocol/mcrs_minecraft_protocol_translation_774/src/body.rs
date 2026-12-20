use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mcrs_minecraft_text::field_name::COMPONENTS;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::any_uuid;
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, Hovers, ObjectContent, apply_block_rules, child_mut, direct_sound,
};
use mcrs_minecraft_protocol_translation_rules::{same_key, source_only_sound, substitute_key};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use mcrs_minecraft_environment_key::environment_attribute_keys::{
    ENVIRONMENT_ATTRIBUTE_774, ENVIRONMENT_ATTRIBUTE_775, EnvironmentAttribute,
};
use mcrs_minecraft_game_registries::test_environment_definition_type_keys::{
    TEST_ENVIRONMENT_DEFINITION_TYPE_774, TEST_ENVIRONMENT_DEFINITION_TYPE_775,
    TestEnvironmentDefinitionType,
};
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::{
    DATA_COMPONENT_PREDICATE_TYPE_774, DATA_COMPONENT_PREDICATE_TYPE_775,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_774, DATA_COMPONENT_TYPE_775,
};
use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_774;

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
};

const WOLF_SOUND_VARIANT: &str = "minecraft:wolf_sound_variant";
const TEST_ENVIRONMENT: &str = "minecraft:test_environment";
const ADULT_SOUNDS: &str = "adult_sounds";
const BABY_SOUNDS: &str = "baby_sounds";
const STEP_SOUND: &str = "step_sound";

const ASSET_ID: &str = "asset_id";
const ATTRIBUTES: &str = "attributes";

const TYPE: &str = "type";
const ALL_OF: &str = "minecraft:all_of";
const DEFINITIONS: &str = "definitions";

const SOUND_ID: &str = "sound_id";
const PREDICATES: &str = "predicates";
const REMOVED: char = '!';
const ID: &str = "id";
const TAG: char = '#';

struct EntrySet {
    component: &'static str,
    field: &'static str,
}

const ENTRY_SETS: [EntrySet; 2] = [
    EntrySet {
        component: "minecraft:damage_resistant",
        field: "types",
    },
    EntrySet {
        component: "minecraft:blocks_attacks",
        field: "bypassed_by",
    },
];

const CAT_VARIANTS: [&str; 11] = [
    "all_black",
    "black",
    "british_shorthair",
    "calico",
    "jellie",
    "persian",
    "ragdoll",
    "red",
    "siamese",
    "tabby",
    "white",
];
const CLIMATES: [&str; 3] = ["cold", "temperate", "warm"];

#[derive(Clone, Copy)]
enum AssetForm {
    Cat,
    Climate(&'static str),
}

struct AssetRow {
    registry: &'static str,
    prefix: &'static str,
    form: AssetForm,
}

const ASSET_ROWS: [AssetRow; 5] = [
    AssetRow {
        registry: "minecraft:cat_variant",
        prefix: "minecraft:entity/cat/",
        form: AssetForm::Cat,
    },
    AssetRow {
        registry: "minecraft:pig_variant",
        prefix: "minecraft:entity/pig/",
        form: AssetForm::Climate("pig"),
    },
    AssetRow {
        registry: "minecraft:cow_variant",
        prefix: "minecraft:entity/cow/",
        form: AssetForm::Climate("cow"),
    },
    AssetRow {
        registry: "minecraft:chicken_variant",
        prefix: "minecraft:entity/chicken/",
        form: AssetForm::Climate("chicken"),
    },
    AssetRow {
        registry: "minecraft:frog_variant",
        prefix: "minecraft:entity/frog/",
        form: AssetForm::Climate("frog"),
    },
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BodyChanges {
    pub(crate) degraded: u64,
    pub(crate) pruned: u64,
}

pub(crate) fn down(registry: &str, body: &mut NbtTag) -> BodyChanges {
    if registry == WOLF_SOUND_VARIANT {
        wolf_sounds(body);
    }
    if registry == TEST_ENVIRONMENT {
        test_environment(body);
    }
    if let (Some(row), NbtTag::Compound(root)) = (
        ASSET_ROWS.iter().find(|row| row.registry == registry),
        &mut *body,
    ) {
        asset_id(row, root);
    }
    let pruned = attributes(body);
    BodyChanges {
        degraded: keys(body),
        pruned,
    }
}

fn wolf_sounds(body: &mut NbtTag) {
    let NbtTag::Compound(root) = body else {
        return;
    };
    let fields = core::mem::take(&mut root.child_tags);
    for (name, value) in fields {
        match (name.as_str(), value) {
            (ADULT_SOUNDS, NbtTag::Compound(adult)) => {
                for (sound, value) in adult.child_tags {
                    if sound != STEP_SOUND {
                        root.child_tags.push((sound, value));
                    }
                }
            }
            (BABY_SOUNDS, _) => {}
            (_, value) => root.child_tags.push((name, value)),
        }
    }
}

fn test_environment(tag: &mut NbtTag) {
    match tag {
        NbtTag::Compound(compound)
            if compound
                .get_string(TYPE)
                .is_some_and(source_only_test_environment) =>
        {
            let mut all_of = NbtCompound::new();
            all_of.put_string(TYPE, ALL_OF.to_string());
            all_of.put_list(DEFINITIONS, Vec::new());
            *compound = all_of;
        }
        NbtTag::Compound(compound) => {
            for (_, child) in &mut compound.child_tags {
                test_environment(child);
            }
        }
        NbtTag::List(list) => list.iter_mut().for_each(test_environment),
        _ => {}
    }
}

fn asset_id(row: &AssetRow, root: &mut NbtCompound) {
    for (name, value) in &mut root.child_tags {
        let NbtTag::String(asset) = value else {
            continue;
        };
        if name != ASSET_ID {
            continue;
        }
        if let Some(mapped) = mapped_asset(row, asset) {
            *asset = mapped;
        }
    }
}

fn mapped_asset(row: &AssetRow, asset: &str) -> Option<String> {
    let name = asset.strip_prefix(row.prefix)?;
    match row.form {
        AssetForm::Cat => {
            let variant = name.strip_prefix("cat_")?;
            CAT_VARIANTS
                .contains(&variant)
                .then(|| format!("{}{variant}", row.prefix))
        }
        AssetForm::Climate(animal) => {
            let climate = name.strip_prefix(animal)?.strip_prefix('_')?;
            CLIMATES
                .contains(&climate)
                .then(|| format!("{}{climate}_{animal}", row.prefix))
        }
    }
}

fn attributes(tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => {
            let mut pruned = 0u64;
            for (name, child) in &mut compound.child_tags {
                if let NbtTag::Compound(map) = child
                    && name == ATTRIBUTES
                {
                    let listed = map.child_tags.len();
                    map.child_tags
                        .retain(|(key, _)| !source_only_attribute(key));
                    let removed = listed.saturating_sub(map.child_tags.len());
                    pruned = pruned.saturating_add(u64::try_from(removed).unwrap_or(u64::MAX));
                }
                pruned = pruned.saturating_add(attributes(child));
            }
            pruned
        }
        NbtTag::List(list) => list.iter_mut().fold(0u64, |pruned, child| {
            pruned.saturating_add(attributes(child))
        }),
        _ => 0,
    }
}

pub(crate) fn compound_keys(compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    let mut dropped = item_components(compound);
    for (name, child) in &mut compound.child_tags {
        if let NbtTag::Compound(predicates) = child
            && name == PREDICATES
        {
            dropped = dropped.saturating_add(predicates_down(predicates));
        }
        let nested = match child {
            NbtTag::String(_) if name == SOUND_ID => 0,
            NbtTag::String(key) if source_only_sound(&SOURCE_ONLY_SOUNDS, key) => {
                *child = direct_sound(core::mem::take(key));
                0
            }
            NbtTag::String(key) => {
                substitute_key(&KEY_SUBSTITUTES, key);
                0
            }
            _ => keys(child),
        };
        dropped = dropped.saturating_add(nested);
    }
    dropped
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => compound_keys(compound),
        NbtTag::List(list) => {
            let mut dropped = 0u64;
            for child in list {
                match child {
                    NbtTag::String(key) => substitute_key(&KEY_SUBSTITUTES, key),
                    _ => dropped = dropped.saturating_add(keys(child)),
                }
            }
            dropped
        }
        NbtTag::String(key) => {
            substitute_key(&KEY_SUBSTITUTES, key);
            0
        }
        _ => 0,
    }
}

fn hover_item(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, hover_components)
}

fn hover_components(item: &str, components: &mut NbtCompound) -> u64 {
    components_down(item, components).saturating_add(compound_keys(components))
}

fn item_components(compound: &mut NbtCompound) -> u64 {
    let Some(NbtTag::Compound(components)) = child_mut(compound, COMPONENTS) else {
        return 0;
    };
    let mut components = core::mem::replace(components, NbtCompound::new());
    let dropped = components_down(compound.get_string(ID).unwrap_or_default(), &mut components);
    if let Some(slot) = child_mut(compound, COMPONENTS) {
        *slot = NbtTag::Compound(components);
    }
    dropped
}

fn components_down(item: &str, components: &mut NbtCompound) -> u64 {
    let mut dropped = 0u64;
    components.child_tags.retain(|(key, value)| {
        let kept = match key.strip_prefix(REMOVED) {
            Some(removed) => !source_only_component(removed),
            None => !source_only_component(key) && !entry_list(key, value),
        };
        if !kept && COMPONENT_DEFAULTS_774.counted(item, key) {
            dropped = dropped.saturating_add(1);
        }
        kept
    });
    dropped
}

fn entry_list(key: &str, value: &NbtTag) -> bool {
    let (NbtTag::Compound(value), Some(set)) = (
        value,
        ENTRY_SETS.iter().find(|set| same_key(set.component, key)),
    ) else {
        return false;
    };
    value
        .get(set.field)
        .is_some_and(|set| !matches!(set, NbtTag::String(tag) if tag.starts_with(TAG)))
}

fn predicates_down(predicates: &mut NbtCompound) -> u64 {
    let listed = predicates.child_tags.len();
    predicates
        .child_tags
        .retain(|(key, _)| !source_only_predicate(key));
    u64::try_from(listed.saturating_sub(predicates.child_tags.len())).unwrap_or(u64::MAX)
}

fn source_only_component(key: &str) -> bool {
    source_only(
        DATA_COMPONENT_TYPE_775.names(),
        DATA_COMPONENT_TYPE_774.names(),
        key,
    )
}

fn source_only_predicate(key: &str) -> bool {
    source_only(
        DATA_COMPONENT_PREDICATE_TYPE_775.names(),
        DATA_COMPONENT_PREDICATE_TYPE_774.names(),
        key,
    )
}

fn source_only(newer: &[&str], older: &[&str], key: &str) -> bool {
    let named = |keys: &[&str]| keys.iter().any(|known| same_key(known, key));
    named(newer) && !named(older)
}

fn source_only_attribute(name: &str) -> bool {
    EnvironmentAttribute::read(name).is_some_and(|key| {
        ENVIRONMENT_ATTRIBUTE_775.id(key).is_some() && ENVIRONMENT_ATTRIBUTE_774.id(key).is_none()
    })
}

fn source_only_test_environment(name: &str) -> bool {
    TestEnvironmentDefinitionType::read(name).is_some_and(|key| {
        TEST_ENVIRONMENT_DEFINITION_TYPE_775.id(key).is_some()
            && TEST_ENVIRONMENT_DEFINITION_TYPE_774.id(key).is_none()
    })
}
