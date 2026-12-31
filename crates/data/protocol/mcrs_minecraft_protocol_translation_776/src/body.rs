use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_26_2;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_text::field_name::COMPONENTS;

use mcrs_minecraft_protocol::nbt::{CompoundRef, NbtCompound, NbtTag, TagRef};

use mcrs_minecraft_protocol_translation_rules::{
    BLOCK_STATE_FIELDS, FieldRule, KeyPreference, KeySubstitute, ListSounds, NbtRules, Place,
    Reach, Refused, SoundIdKey, SoundRule, TypedData, ValueRule, drop_source_only_attributes,
    drop_source_only_tracks, same_key,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};
use crate::renames;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_protocol_layout::LayoutPair;

pub(crate) const TRIM_PALETTE_PREFIX: &str = "minecraft:trim/";
pub(crate) const DARKER_TRIM_ASSETS: [&str; 5] = ["iron", "netherite", "copper", "gold", "diamond"];

pub(crate) static NBT_RULES: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_26_2),
    keys: &KEY_SUBSTITUTES,
    conversions: &CONVERSIONS,
    fields: &FIELDS,
    blocks: &BLOCK_RULES,
    renames: &renames::COMPONENTS,
    prefer: &PREFERRED,
    sound: Some(SoundRule {
        degraded: 0,
        lists: ListSounds::AnyDirectsAll,
        sound_id: SoundIdKey::Substitute,
    }),
    typed: TypedData::Walked,
    ..NbtRules::EMPTY
};

static BODIES: NbtRules = NbtRules {
    fields: &[POPLAR],
    typed: TypedData::WalkedBy(&NBT_RULES),
    ..NBT_RULES
};

static PREFERRED: [KeyPreference; 3] = [
    KeyPreference {
        field: Some("Name"),
        registry: "minecraft:block",
        reach: Reach::ValueAndList,
    },
    KeyPreference {
        field: Some("blocks"),
        registry: "minecraft:block",
        reach: Reach::ValueAndList,
    },
    KeyPreference {
        field: None,
        registry: "minecraft:item",
        reach: Reach::ValueAndList,
    },
];

const POPLAR: FieldRule = FieldRule {
    holds: |key| POPLAR_LEAVES.iter().any(|leaves| key == leaves.key),
    convert: poplar_leaves,
};

static FIELDS: [FieldRule; 3] = [
    FieldRule {
        holds: |key| key == SHERDS,
        convert: sherd_field,
    },
    FieldRule {
        holds: |key| BLOCK_STATE_FIELDS.contains(&key),
        convert: state_fields,
    },
    POPLAR,
];

static CONVERSIONS: [ValueRule; 7] = [
    ValueRule {
        place: Place::Component(DataComponentType::PotDecorations),
        convert: pot_decorations,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Trim),
        convert: trim,
    },
    ValueRule {
        place: Place::Component(DataComponentType::ProvidesTrimMaterial),
        convert: provided_material,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Instrument),
        convert: direct_instrument,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Consumable),
        convert: consume_effects,
    },
    ValueRule {
        place: Place::Component(DataComponentType::DeathProtection),
        convert: consume_effects,
    },
    ValueRule {
        place: Place::Predicate(DataComponentPredicateType::PotionContents),
        convert: potion_predicate,
    },
];

const SHERDS: &str = "sherds";

const AIR: &str = "minecraft:air";
const POTIONS: &str = "potions";
const MATERIAL: &str = "material";
const DURABILITY_DAMAGE: &str = "durability_damage";
const EFFECT_LISTS: [&str; 2] = ["on_consume_effects", "death_effects"];
const TELEPORT: &str = "minecraft:teleport_randomly";
const DIRECTIONAL_PARTICLES: &str = "directional_particles";
pub(crate) const SHERD_SIDES: [&str; 4] = ["back", "left", "right", "front"];
const BRICK: &str = "minecraft:brick";
const ASSET_NAME: &str = "asset_name";
const PALETTE_ID: &str = "palette_id";
const EFFECTS: &str = "effects";
const SIMPLE_STATE_PROVIDER: &str = "minecraft:simple_state_provider";
const TINTED_LEAVES: &str = "minecraft:tinted_leaves";
const TRIM_MATERIAL: &str = "minecraft:trim_material";
const INSTRUMENT: &str = "minecraft:instrument";
const ENCHANTMENT: &str = "minecraft:enchantment";
const BIOME: &str = "minecraft:worldgen/biome";
const MAP_DECORATION_TYPE: &str = "minecraft:map_decoration_type";

const MIN_USE_DURATION: f32 = 0.05;

pub(crate) struct PoplarLeaves {
    pub key: &'static str,
    pub particle: ParticleType,
    pub color: u32,
}

pub(crate) const POPLAR_LEAVES: [PoplarLeaves; 3] = [
    PoplarLeaves {
        key: "minecraft:red_poplar_leaves",
        particle: ParticleType::RedPoplarLeaves,
        color: 0xFFFF_483A,
    },
    PoplarLeaves {
        key: "minecraft:orange_poplar_leaves",
        particle: ParticleType::OrangePoplarLeaves,
        color: 0xFFFF_761B,
    },
    PoplarLeaves {
        key: "minecraft:yellow_poplar_leaves",
        particle: ParticleType::YellowPoplarLeaves,
        color: 0xFFFF_A62E,
    },
];

#[derive(Default)]
pub(crate) struct Removed {
    pub(crate) degraded: u64,
    pub(crate) pruned: u64,
}

pub(crate) fn down(registry: &str, body: &mut NbtTag) -> Removed {
    let mut removed = Removed {
        degraded: 0,
        pruned: drop_source_only_attributes(NBT_RULES.layouts, body)
            .saturating_add(drop_source_only_tracks(NBT_RULES.layouts, registry, body)),
    };
    match registry {
        TRIM_MATERIAL => trim_material(body),
        INSTRUMENT => removed.degraded = instrument(body),
        BIOME => biome(body),
        ENCHANTMENT => enchantment(body),
        _ => {}
    }
    removed.degraded = removed
        .degraded
        .saturating_add(BODIES.body(Direction::Down, body));
    removed
}

fn take_string(compound: &mut NbtCompound, name: &str) -> Option<String> {
    compound.get_str(name)?;
    match compound.remove(name) {
        Some(NbtTag::String(value)) => Some(value.into()),
        _ => None,
    }
}

pub(crate) fn asset_name(palette: &str) -> &str {
    let path = palette.split_once(':').map_or(palette, |(_, path)| path);
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn trim_material(body: &mut NbtTag) {
    let NbtTag::Compound(root) = body else {
        return;
    };
    let Some(palette) = take_string(root, PALETTE_ID) else {
        return;
    };
    let name = asset_name(&palette).to_string();
    if DARKER_TRIM_ASSETS.contains(&name.as_str()) {
        let mut overrides = NbtCompound::new();
        overrides.insert(
            alloc::format!("minecraft:{name}"),
            alloc::format!("{name}_darker"),
        );
        root.insert("override_armor_assets", overrides);
    }
    root.insert(ASSET_NAME, name);
}

fn trim_material_up(body: &mut NbtTag) {
    let NbtTag::Compound(root) = body else {
        return;
    };
    let Some(asset) = take_string(root, ASSET_NAME) else {
        return;
    };
    root.remove("override_armor_assets");
    root.insert(PALETTE_ID, alloc::format!("{TRIM_PALETTE_PREFIX}{asset}"));
}

fn instrument(body: &mut NbtTag) -> u64 {
    let NbtTag::Compound(root) = body else {
        return 0;
    };
    match root.get_mut("use_duration") {
        Some(NbtTag::Float(duration)) if *duration <= 0.0 => {
            *duration = MIN_USE_DURATION;
            1
        }
        _ => 0,
    }
}

fn biome(body: &mut NbtTag) {
    let NbtTag::Compound(root) = body else {
        return;
    };
    let Some(NbtTag::Compound(attributes)) = root.get_mut("attributes") else {
        return;
    };
    for (_, value) in attributes.iter_mut() {
        let NbtTag::Compound(modifier) = value else {
            continue;
        };
        if modifier.get_str("modifier").as_deref() != Some("append") {
            continue;
        }
        if let Some(argument) = modifier.remove("argument") {
            *value = argument;
        }
    }
}

fn enchantment(tag: &mut NbtTag) {
    match tag {
        NbtTag::Compound(compound) => {
            for (name, child) in compound.iter_mut() {
                match name {
                    "requirements" => condition(child),
                    "block_state" => state_provider(child),
                    _ => enchantment(child),
                }
            }
        }
        NbtTag::List(list) => list.items_mut().iter_mut().for_each(enchantment),
        _ => {}
    }
}

fn condition(tag: &mut NbtTag) {
    match tag {
        NbtTag::List(list) => list.items_mut().iter_mut().for_each(condition),
        NbtTag::Compound(compound) => {
            compound.rename_keys(|name, child| {
                match name {
                    "type" => return Some("condition".into()),
                    "terms" | "term" => condition(child),
                    "predicate" => damage_source_tags(child),
                    _ => {}
                }
                None
            });
        }
        _ => {}
    }
}

fn damage_source_tags(predicate: &mut NbtTag) {
    let NbtTag::Compound(predicate) = predicate else {
        return;
    };
    let Some(NbtTag::List(tags)) = predicate.get_mut("tags") else {
        return;
    };
    for tag in tags.items_mut() {
        let NbtTag::Compound(tag) = tag else {
            continue;
        };
        if let Some(NbtTag::String(id)) = tag.get_mut("id")
            && let Some(bare) = id.strip_prefix('#')
        {
            *id = bare.into();
        }
    }
}

fn state_provider(tag: &mut NbtTag) {
    let state = match tag {
        NbtTag::Compound(compound) if !compound.contains_key("type") => {
            block_state(core::mem::replace(compound, NbtCompound::new()))
        }
        _ => air_state(),
    };
    let mut provider = NbtCompound::new();
    provider.insert("type", SIMPLE_STATE_PROVIDER.to_string());
    provider.insert("state", state);
    *tag = NbtTag::Compound(provider);
}

fn air_state() -> NbtCompound {
    let mut state = NbtCompound::new();
    state.insert("Name", AIR.to_string());
    state
}

pub(crate) fn block_state(mut source: NbtCompound) -> NbtCompound {
    if source.contains_key("Name") {
        return source;
    }
    let mut state = NbtCompound::new();
    let name = match source.remove("id") {
        Some(NbtTag::String(name)) => name,
        _ => AIR.into(),
    };
    state.insert("Name", name);
    if let Some(properties @ NbtTag::Compound(_)) = source.remove("properties") {
        state.insert("Properties", properties);
    }
    state
}

fn poplar_leaves(hop: Direction, compound: &mut NbtCompound) -> u64 {
    if hop == Direction::Up {
        return 0;
    }
    let Some(NbtTag::String(key)) = compound.get_mut("type") else {
        return 0;
    };
    let Some(leaves) = POPLAR_LEAVES.iter().find(|leaves| key == leaves.key) else {
        return 0;
    };
    *key = TINTED_LEAVES.into();
    compound.insert("color", leaves.color.cast_signed());
    0
}

fn sherd_field(hop: Direction, compound: &mut NbtCompound) -> u64 {
    let Some(tag) = compound.get_mut(SHERDS) else {
        return 0;
    };
    match hop {
        Direction::Down => sherds(tag),
        Direction::Up => {
            sherd_stacks(tag);
            0
        }
    }
}

fn state_fields(hop: Direction, compound: &mut NbtCompound) -> u64 {
    for (name, child) in compound.iter_mut() {
        if BLOCK_STATE_FIELDS.contains(&name) {
            match hop {
                Direction::Down => state(child),
                Direction::Up => state_up(child),
            }
        }
    }
    0
}

pub(crate) fn map_decorations(root: &mut NbtCompound) {
    for (_, child) in root.iter_mut() {
        let NbtTag::Compound(decoration) = child else {
            continue;
        };
        if ["x", "z", "rotation"]
            .iter()
            .any(|field| !decoration.contains_key(field))
        {
            continue;
        }
        if let Some(NbtTag::String(key)) = decoration.get_mut("type") {
            let row = KeySubstitute::rows(&KEY_SUBSTITUTES, key)
                .iter()
                .find(|row| row.registry == MAP_DECORATION_TYPE);
            if let Some(row) = row {
                *key = row.substitute.into();
            }
        }
    }
}

fn potion_predicate(hop: Direction, predicate: &mut NbtTag) -> Result<u64, Refused> {
    if hop == Direction::Up {
        if matches!(predicate, NbtTag::String(_) | NbtTag::List(_)) {
            let mut fields = NbtCompound::new();
            fields.insert(POTIONS, core::mem::replace(predicate, NbtTag::Byte(0)));
            *predicate = NbtTag::Compound(fields);
        }
        return Ok(0);
    }
    let NbtTag::Compound(fields) = predicate else {
        return Ok(0);
    };
    let effects = fields.contains_key(EFFECTS);
    let potions = fields.remove(POTIONS).ok_or(Refused)?;
    *predicate = potions;
    Ok(u64::from(effects))
}

fn pot_decorations(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    Ok(match (hop, &*value) {
        (Direction::Down, NbtTag::Compound(_)) => sherds(value),
        (Direction::Up, NbtTag::List(_)) => {
            sherd_stacks(value);
            0
        }
        _ => 0,
    })
}

fn trim(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    match value {
        NbtTag::Compound(trim) => trim
            .get_mut(MATERIAL)
            .map_or(Ok(0), |material| provided_material(hop, material)),
        _ => Ok(0),
    }
}

fn provided_material(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    match hop {
        Direction::Down => trim_material(value),
        Direction::Up => trim_material_up(value),
    }
    Ok(0)
}

fn direct_instrument(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    if hop == Direction::Up {
        return Ok(0);
    }
    let damaged = matches!(value, NbtTag::Compound(fields) if fields
        .get(DURABILITY_DAMAGE)
        .is_some_and(|damage| !matches!(damage, TagRef::Int(0))));
    Ok(instrument(value).saturating_add(u64::from(damaged)))
}

fn consume_effects(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    let NbtTag::Compound(fields) = value else {
        return Ok(0);
    };
    if hop == Direction::Up {
        return Ok(0);
    }
    let mut lost = 0u64;
    for list in EFFECT_LISTS {
        let Some(NbtTag::List(effects)) = fields.get_mut(list) else {
            continue;
        };
        for effect in effects.items_mut() {
            let NbtTag::Compound(effect) = effect else {
                continue;
            };
            if effect
                .get_str("type")
                .is_some_and(|kind| same_key(TELEPORT, &kind))
                && effect.remove(DIRECTIONAL_PARTICLES) == Some(NbtTag::Byte(0))
            {
                lost = lost.saturating_add(1);
            }
        }
    }
    Ok(lost)
}

pub(crate) fn sherd_stacks(tag: &mut NbtTag) {
    let NbtTag::List(items) = tag else {
        return;
    };
    let mut stacks = NbtCompound::new();
    for (index, side) in SHERD_SIDES.iter().enumerate() {
        let id = match items.get(index) {
            Some(TagRef::String(id)) => id.as_str().into_owned(),
            _ => BRICK.into(),
        };
        let mut stack = NbtCompound::new();
        stack.insert("id", id);
        stacks.insert(*side, stack);
    }
    *tag = NbtTag::Compound(stacks);
}

pub(crate) fn sherds(tag: &mut NbtTag) -> u64 {
    let NbtTag::Compound(stacks) = tag else {
        return 0;
    };
    let lost = SHERD_SIDES
        .iter()
        .filter(|side| matches!(stacks.get(side), Some(TagRef::Compound(stack)) if !is_one_plain_item(stack)))
        .count();
    let items: Vec<NbtTag> = SHERD_SIDES
        .iter()
        .map(|side| match stacks.get(side) {
            Some(TagRef::String(id)) => NbtTag::String(id.into()),
            Some(TagRef::Compound(stack)) => match stack.get("id") {
                Some(TagRef::String(id)) => NbtTag::String(id.into()),
                _ => NbtTag::from(BRICK.to_string()),
            },
            _ => NbtTag::from(BRICK.to_string()),
        })
        .collect();
    *tag = NbtTag::from(items);
    u64::try_from(lost).unwrap_or(u64::MAX)
}

fn is_one_plain_item(stack: CompoundRef<'_>) -> bool {
    matches!(stack.get("count"), None | Some(TagRef::Int(1)))
        && !matches!(stack.get(COMPONENTS), Some(TagRef::Compound(components)) if !components.is_empty())
}

fn state_up(tag: &mut NbtTag) {
    let NbtTag::Compound(compound) = tag else {
        return;
    };
    compound.rename_keys(|name, _| match name {
        "Name" => Some("id".into()),
        "Properties" => Some("properties".into()),
        _ => None,
    });
}

fn state(tag: &mut NbtTag) {
    match tag {
        NbtTag::String(name) => {
            let mut state = NbtCompound::new();
            state.insert("Name", core::mem::take(name));
            *tag = NbtTag::Compound(state);
        }
        NbtTag::Compound(compound) => {
            *compound = block_state(core::mem::replace(compound, NbtCompound::new()));
        }
        _ => {}
    }
}
