use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_11;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::{
    CompoundWalk, KeyWalk, ListSounds, NbtRules, ObjectContent, Place, Refused, Side, SoundIdKey,
    SoundRule, TextForm, ValueRule, retain_counted,
};
use mcrs_minecraft_protocol_translation_rules::{source_only_in, substitute_key};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair};

static WALK: CompoundWalk<()> = CompoundWalk {
    keys: KeyWalk::flat(
        |(), key| substitute_key(&KEY_SUBSTITUTES, key),
        SoundRule::of(
            Schema::of(PROTOCOL_1_21_11),
            0,
            ListSounds::Skip,
            SoundIdKey::Skip,
        ),
    ),
    reshape: |_, _| {},
    field: |_, _, _| None,
    predicates: predicates_down,
};

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_11),
    down_source: Side::Older,
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Nbt,
    finish: None,
    conversions: &CONVERSIONS,
    fields: &[],
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &[],
    reads: |_, _| false,
};

static CONVERSIONS: [ValueRule; 1] = [ValueRule {
    place: Place::Predicate(DataComponentPredicateType::VillagerVariant),
    convert: removed,
}];

fn removed(_: Direction, _: &mut NbtTag) -> Result<u64, Refused> {
    Err(Refused)
}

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
                    pruned = pruned
                        .saturating_add(retain_counted(&mut map.child_tags, |(key, _)| {
                            !source_only_attribute(key)
                        }));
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

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    WALK.tag(&HOVERS, Direction::Down, tag, ())
}

fn predicates_down(_: &NbtRules, predicates: &mut NbtCompound) -> u64 {
    retain_counted(&mut predicates.child_tags, |(key, _)| {
        !source_only_predicate(key)
    })
}

fn source_only_predicate(key: &str) -> bool {
    source_only_in(HOVERS.layouts, KeyTable::DataComponentPredicateType, key)
}

fn source_only_attribute(name: &str) -> bool {
    source_only_in(HOVERS.layouts, KeyTable::EnvironmentAttribute, name)
}

fn source_only_test_environment(name: &str) -> bool {
    source_only_in(
        HOVERS.layouts,
        KeyTable::TestEnvironmentDefinitionType,
        name,
    )
}
