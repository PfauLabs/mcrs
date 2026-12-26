use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_26_2;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};
use mcrs_minecraft_text::field_name::COMPONENTS;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::source_only_in;
use mcrs_minecraft_protocol_translation_rules::{
    KeySubstitute, KeyWalk, ListSounds, Mapped, NbtConversion, NbtRules, ObjectContent, Place,
    SoundIdKey, SoundRule, Step, apply_block_rules, child_mut, never_changes, retain_counted,
    same_key,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};
use crate::renames;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair};

pub(crate) const DARKER_TRIM_ASSETS: [&str; 5] = ["iron", "netherite", "copper", "gold", "diamond"];

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_26_2),
    keys: &KEY_SUBSTITUTES,
    item: None,
    conversions: &CONVERSIONS,
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &renames::COMPONENTS,
};

static CONVERSIONS: [NbtConversion; 11] = [
    NbtConversion {
        place: Place::Component(DataComponentType::PotDecorations),
        convert: pot_decorations,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Trim),
        convert: trim,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::ProvidesTrimMaterial),
        convert: provided_material,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Instrument),
        convert: direct_instrument,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Consumable),
        convert: consume_effects,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::DeathProtection),
        convert: consume_effects,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::EntityData),
        convert: nbt_data,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::BucketEntityData),
        convert: nbt_data,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::BlockEntityData),
        convert: nbt_data,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Bees),
        convert: nbt_data,
    },
    NbtConversion {
        place: Place::Predicate(DataComponentPredicateType::PotionContents),
        convert: potion_predicate,
    },
];

const SHERDS: &str = "sherds";
const STATE_FIELDS: [&str; 6] = [
    "BlockState",
    "block_state",
    "carriedBlockState",
    "inBlockState",
    "DisplayState",
    "blockState",
];

#[derive(Clone, Copy)]
pub(crate) enum Way {
    Down,
    Up,
}

const AIR: &str = "minecraft:air";
const PREDICATES: &str = "predicates";
const POTION_CONTENTS: &str = "minecraft:potion_contents";
const POTIONS: &str = "potions";
const POT_DECORATIONS: &str = "minecraft:pot_decorations";
const LOCK: &str = "lock";
const MATERIAL: &str = "material";
const DURABILITY_DAMAGE: &str = "durability_damage";
const EFFECT_LISTS: [&str; 2] = ["on_consume_effects", "death_effects"];
const TELEPORT: &str = "minecraft:teleport_randomly";
const DIRECTIONAL_PARTICLES: &str = "directional_particles";
pub(crate) const SHERD_SIDES: [&str; 4] = ["back", "left", "right", "front"];
const BRICK: &str = "minecraft:brick";
const EFFECTS: &str = "effects";
const SIMPLE_STATE_PROVIDER: &str = "minecraft:simple_state_provider";
const TINTED_LEAVES: &str = "minecraft:tinted_leaves";
const TRIM_MATERIAL: &str = "minecraft:trim_material";
const INSTRUMENT: &str = "minecraft:instrument";
const ENCHANTMENT: &str = "minecraft:enchantment";
const BIOME: &str = "minecraft:worldgen/biome";
const MAP_DECORATION_TYPE: &str = "minecraft:map_decoration_type";
const ID: &str = "id";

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Preferred {
    Block,
    Item,
}

#[derive(Default)]
pub(crate) struct Removed {
    pub(crate) degraded: u64,
    pub(crate) pruned: u64,
}

pub(crate) fn down(registry: &str, body: &mut NbtTag) -> Removed {
    let mut removed = Removed::default();
    match registry {
        TRIM_MATERIAL => trim_material(body),
        INSTRUMENT => removed.degraded = instrument(body),
        BIOME => removed.pruned = biome(body),
        ENCHANTMENT => {
            enchantment(body);
            potion_predicates_in(body);
        }
        _ => {}
    }
    removed.degraded = removed
        .degraded
        .saturating_add(keys(&HOVERS, body, Preferred::Item));
    removed
}

fn take_child(compound: &mut NbtCompound, name: &str) -> Option<NbtTag> {
    let tag = child_mut(compound, name).map(|tag| core::mem::replace(tag, NbtTag::End));
    compound.child_tags.retain(|(key, _)| key != name);
    tag
}

fn trim_material(body: &mut NbtTag) {
    let NbtTag::Compound(root) = body else {
        return;
    };
    let Some(NbtTag::String(palette)) = take_child(root, "palette_id") else {
        return;
    };
    let name = palette.rsplit('/').next().unwrap_or(&palette).to_string();
    if DARKER_TRIM_ASSETS.contains(&name.as_str()) {
        let mut overrides = NbtCompound::new();
        overrides.put_string(
            &alloc::format!("minecraft:{name}"),
            alloc::format!("{name}_darker"),
        );
        root.put_component("override_armor_assets", overrides);
    }
    root.put_string("asset_name", name);
}

fn instrument(body: &mut NbtTag) -> u64 {
    let NbtTag::Compound(root) = body else {
        return 0;
    };
    match child_mut(root, "use_duration") {
        Some(NbtTag::Float(duration)) if *duration <= 0.0 => {
            *duration = MIN_USE_DURATION;
            1
        }
        _ => 0,
    }
}

fn biome(body: &mut NbtTag) -> u64 {
    let NbtTag::Compound(root) = body else {
        return 0;
    };
    let Some(NbtTag::Compound(attributes)) = child_mut(root, "attributes") else {
        return 0;
    };
    let pruned = retain_counted(&mut attributes.child_tags, |(name, _)| {
        !source_only_attribute(name)
    });
    for (_, value) in &mut attributes.child_tags {
        let NbtTag::Compound(modifier) = value else {
            continue;
        };
        if modifier.get_string("modifier") != Some("append") {
            continue;
        }
        if let Some(argument) = take_child(modifier, "argument") {
            *value = argument;
        }
    }
    pruned
}

fn enchantment(tag: &mut NbtTag) {
    match tag {
        NbtTag::Compound(compound) => {
            for (name, child) in &mut compound.child_tags {
                match name.as_str() {
                    "requirements" => condition(child),
                    "block_state" => state_provider(child),
                    _ => enchantment(child),
                }
            }
        }
        NbtTag::List(list) => list.iter_mut().for_each(enchantment),
        _ => {}
    }
}

fn condition(tag: &mut NbtTag) {
    match tag {
        NbtTag::List(list) => list.iter_mut().for_each(condition),
        NbtTag::Compound(compound) => {
            for (name, child) in &mut compound.child_tags {
                match name.as_str() {
                    "type" => *name = "condition".to_string(),
                    "terms" | "term" => condition(child),
                    "predicate" => damage_source_tags(child),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn damage_source_tags(predicate: &mut NbtTag) {
    let NbtTag::Compound(predicate) = predicate else {
        return;
    };
    let Some(NbtTag::List(tags)) = child_mut(predicate, "tags") else {
        return;
    };
    for tag in tags {
        let NbtTag::Compound(tag) = tag else {
            continue;
        };
        if let Some(NbtTag::String(id)) = child_mut(tag, "id")
            && let Some(bare) = id.strip_prefix('#')
        {
            *id = bare.to_string();
        }
    }
}

fn state_provider(tag: &mut NbtTag) {
    let state = match tag {
        NbtTag::Compound(compound) if compound.get("type").is_none() => {
            block_state(core::mem::replace(compound, NbtCompound::new()))
        }
        _ => air_state(),
    };
    let mut provider = NbtCompound::new();
    provider.put_string("type", SIMPLE_STATE_PROVIDER.to_string());
    provider.put_component("state", state);
    *tag = NbtTag::Compound(provider);
}

fn air_state() -> NbtCompound {
    let mut state = NbtCompound::new();
    state.put_string("Name", AIR.to_string());
    state
}

pub(crate) fn block_state(mut source: NbtCompound) -> NbtCompound {
    if source.get("Name").is_some() {
        return source;
    }
    let mut state = NbtCompound::new();
    let name = match take_child(&mut source, "id") {
        Some(NbtTag::String(name)) => name,
        _ => AIR.to_string(),
    };
    state.put_string("Name", name);
    if let Some(properties @ NbtTag::Compound(_)) = take_child(&mut source, "properties") {
        state.put("Properties", properties);
    }
    state
}

static WALK: KeyWalk<Preferred> = KeyWalk {
    keys: substitute,
    hint: preferred,
    list_hint: |hint| hint,
    sound: SoundRule::of(
        Schema::of(PROTOCOL_26_2),
        0,
        ListSounds::AnyDirectsAll,
        SoundIdKey::Substitute,
    ),
};

pub(crate) fn down_tag(hovers: &NbtRules, tag: &mut NbtTag) -> u64 {
    walk(tag, Way::Down);
    keys(hovers, tag, Preferred::Item)
}

pub(crate) fn keys(hovers: &NbtRules, tag: &mut NbtTag, hint: Preferred) -> u64 {
    WALK.tag(tag, hint, &mut |compound| compound_keys(hovers, compound))
}

fn compound_keys(hovers: &NbtRules, compound: &mut NbtCompound) -> u64 {
    poplar_leaves(compound);
    apply_block_rules(compound, &BLOCK_RULES);
    let item = compound
        .get(COMPONENTS)
        .and(compound.get_string(ID))
        .map(ToString::to_string)
        .unwrap_or_default();
    let mut dropped = 0u64;
    compound.child_tags.retain_mut(|(name, child)| {
        if name == LOCK {
            let lost = hovers.lock(child);
            dropped = dropped.saturating_add(lost.unwrap_or(1));
            return lost.is_some();
        }
        let lost = match child {
            NbtTag::Compound(components) if name == COMPONENTS => {
                hovers.components(&item, components)
            }
            _ => WALK.child(name, child, &mut |inner| compound_keys(hovers, inner)),
        };
        dropped = dropped.saturating_add(lost);
        true
    });
    dropped
}

fn preferred(field: &str) -> Preferred {
    match field {
        "Name" | "blocks" => Preferred::Block,
        _ => Preferred::Item,
    }
}

fn poplar_leaves(compound: &mut NbtCompound) {
    let Some(NbtTag::String(key)) = child_mut(compound, "type") else {
        return;
    };
    let Some(leaves) = POPLAR_LEAVES.iter().find(|leaves| key == leaves.key) else {
        return;
    };
    *key = TINTED_LEAVES.to_string();
    compound.put_int("color", leaves.color.cast_signed());
}

pub(crate) fn map_decorations(root: &mut NbtCompound) {
    for (_, child) in &mut root.child_tags {
        let NbtTag::Compound(decoration) = child else {
            continue;
        };
        if ["x", "z", "rotation"]
            .iter()
            .any(|field| decoration.get(field).is_none())
        {
            continue;
        }
        if let Some(NbtTag::String(key)) = child_mut(decoration, "type") {
            let row = KeySubstitute::rows(&KEY_SUBSTITUTES, key)
                .iter()
                .find(|row| row.registry == MAP_DECORATION_TYPE);
            if let Some(row) = row {
                *key = row.substitute.to_string();
            }
        }
    }
}

fn substitute(preferred: Preferred, key: &mut String) {
    let rows = KeySubstitute::rows(&KEY_SUBSTITUTES, key);
    let candidates = || {
        rows.iter()
            .filter(|row| row.registry != MAP_DECORATION_TYPE)
    };
    let wanted = match preferred {
        Preferred::Block => "minecraft:block",
        Preferred::Item => "minecraft:item",
    };
    let row = candidates()
        .find(|row| row.registry == wanted)
        .or_else(|| candidates().next());
    if let Some(row) = row {
        *key = row.substitute.to_string();
    }
}

fn potion_predicate(hop: Direction, predicate: &mut NbtTag) -> Step {
    if hop == Direction::Up {
        return Step::Kept;
    }
    let NbtTag::Compound(fields) = predicate else {
        return Step::Kept;
    };
    let effects = fields.get(EFFECTS).is_some();
    let Some(potions) = take_child(fields, POTIONS) else {
        return Step::Removed;
    };
    *predicate = potions;
    Step::Changed {
        lost: u64::from(effects),
    }
}

fn pot_decorations(hop: Direction, value: &mut NbtTag) -> Step {
    if hop == Direction::Up || !matches!(value, NbtTag::Compound(_)) {
        return Step::Kept;
    }
    Step::Changed {
        lost: sherds(value),
    }
}

fn trim(hop: Direction, value: &mut NbtTag) -> Step {
    match value {
        NbtTag::Compound(trim) if hop == Direction::Down => child_mut(trim, MATERIAL)
            .map_or(Step::Kept, |material| provided_material(hop, material)),
        _ => Step::Kept,
    }
}

fn provided_material(hop: Direction, value: &mut NbtTag) -> Step {
    match hop {
        Direction::Up => Step::Kept,
        Direction::Down => Step::compared(value, |value| {
            trim_material(value);
            0
        }),
    }
}

fn direct_instrument(hop: Direction, value: &mut NbtTag) -> Step {
    if hop == Direction::Up {
        return Step::Kept;
    }
    let damaged = matches!(value, NbtTag::Compound(fields) if fields
        .get(DURABILITY_DAMAGE)
        .is_some_and(|damage| !matches!(damage, NbtTag::Int(0))));
    let floored = Step::compared(value, instrument);
    match floored {
        Step::Changed { lost } => Step::Changed {
            lost: lost.saturating_add(u64::from(damaged)),
        },
        _ if damaged => Step::Changed { lost: 1 },
        _ => floored,
    }
}

fn consume_effects(hop: Direction, value: &mut NbtTag) -> Step {
    let NbtTag::Compound(fields) = value else {
        return Step::Kept;
    };
    if hop == Direction::Up {
        return Step::Kept;
    }
    let mut lost = 0u64;
    for list in EFFECT_LISTS {
        let Some(NbtTag::List(effects)) = child_mut(fields, list) else {
            continue;
        };
        for effect in effects {
            let NbtTag::Compound(effect) = effect else {
                continue;
            };
            if effect
                .get_string("type")
                .is_some_and(|kind| same_key(TELEPORT, kind))
                && take_child(effect, DIRECTIONAL_PARTICLES) == Some(NbtTag::Byte(0))
            {
                lost = lost.saturating_add(1);
            }
        }
    }
    if lost == 0 {
        Step::Kept
    } else {
        Step::Changed { lost }
    }
}

fn nbt_data(hop: Direction, value: &mut NbtTag) -> Step {
    match hop {
        Direction::Up => Step::Kept,
        Direction::Down => Step::compared(value, |value| down_tag(&HOVERS, value)),
    }
}

fn potion_predicates_in(tag: &mut NbtTag) {
    each_named(tag, &mut |name, holder| {
        if name == PREDICATES {
            potion_predicates_down(holder);
        }
    });
}

pub(crate) fn newer_forms_up(tag: &mut NbtTag) -> Mapped {
    let mut mapped = Mapped::default();
    each_named(tag, &mut |name, holder| match name {
        PREDICATES => potion_predicates_up(holder, &mut mapped),
        COMPONENTS => pot_decorations_up(holder, &mut mapped),
        _ => {}
    });
    mapped
}

fn potion_predicates_down(predicates: &mut NbtCompound) {
    predicates.child_tags.retain_mut(|(name, predicate)| {
        !same_key(POTION_CONTENTS, name)
            || potion_predicate(Direction::Down, predicate) != Step::Removed
    });
}

fn potion_predicates_up(predicates: &mut NbtCompound, mapped: &mut Mapped) {
    for (name, predicate) in &mut predicates.child_tags {
        if same_key(POTION_CONTENTS, name)
            && matches!(predicate, NbtTag::String(_) | NbtTag::List(_))
        {
            let mut fields = NbtCompound::new();
            fields.put(POTIONS, core::mem::replace(predicate, NbtTag::End));
            *predicate = NbtTag::Compound(fields);
            mapped.changed = true;
        }
    }
}

fn pot_decorations_up(components: &mut NbtCompound, mapped: &mut Mapped) {
    for (name, value) in &mut components.child_tags {
        if same_key(POT_DECORATIONS, name) && matches!(value, NbtTag::List(_)) {
            sherd_stacks(value);
            mapped.changed = true;
        }
    }
}

fn each_named(tag: &mut NbtTag, visit: &mut impl FnMut(&str, &mut NbtCompound)) {
    match tag {
        NbtTag::List(list) => list.iter_mut().for_each(|child| each_named(child, visit)),
        NbtTag::Compound(compound) => {
            for (name, child) in &mut compound.child_tags {
                if never_changes(name) {
                    continue;
                }
                if let NbtTag::Compound(holder) = child {
                    visit(name, holder);
                }
                each_named(child, visit);
            }
        }
        _ => {}
    }
}

fn source_only_attribute(name: &str) -> bool {
    source_only_in(HOVERS.layouts, KeyTable::EnvironmentAttribute, name)
}

pub(crate) fn sherd_stacks(tag: &mut NbtTag) {
    let NbtTag::List(items) = tag else {
        return;
    };
    let mut stacks = NbtCompound::new();
    for (index, side) in SHERD_SIDES.iter().enumerate() {
        let id = match items.get(index) {
            Some(NbtTag::String(id)) => id.clone(),
            _ => BRICK.to_string(),
        };
        let mut stack = NbtCompound::new();
        stack.put_string("id", id);
        stacks.put_component(side, stack);
    }
    *tag = NbtTag::Compound(stacks);
}

pub(crate) fn sherds(tag: &mut NbtTag) -> u64 {
    let NbtTag::Compound(stacks) = tag else {
        return 0;
    };
    let lost = SHERD_SIDES
        .iter()
        .filter(|side| matches!(stacks.get(side), Some(NbtTag::Compound(stack)) if !is_one_plain_item(stack)))
        .count();
    let items: Vec<NbtTag> = SHERD_SIDES
        .iter()
        .map(|side| match stacks.get(side) {
            Some(NbtTag::Compound(stack)) => match stack.get("id") {
                Some(NbtTag::String(id)) => NbtTag::String(id.clone()),
                _ => NbtTag::String(BRICK.to_string()),
            },
            _ => NbtTag::String(BRICK.to_string()),
        })
        .collect();
    *tag = NbtTag::List(items);
    u64::try_from(lost).unwrap_or(u64::MAX)
}

fn is_one_plain_item(stack: &NbtCompound) -> bool {
    matches!(stack.get("count"), None | Some(NbtTag::Int(1)))
        && !matches!(stack.get(COMPONENTS), Some(NbtTag::Compound(components)) if !components.is_empty())
}

fn walk(tag: &mut NbtTag, way: Way) {
    match tag {
        NbtTag::Compound(compound) => walk_compound(compound, way),
        NbtTag::List(list) => list.iter_mut().for_each(|child| walk(child, way)),
        _ => {}
    }
}

pub(crate) fn walk_compound(compound: &mut NbtCompound, way: Way) {
    for (name, child) in &mut compound.child_tags {
        if never_changes(name) {
            continue;
        }
        if name == SHERDS {
            match way {
                Way::Down => {
                    sherds(child);
                }
                Way::Up => sherd_stacks(child),
            }
        } else if STATE_FIELDS.contains(&name.as_str()) {
            match way {
                Way::Down => state(child),
                Way::Up => state_up(child),
            }
        } else {
            walk(child, way);
        }
    }
}

fn state_up(tag: &mut NbtTag) {
    let NbtTag::Compound(compound) = tag else {
        return;
    };
    for (name, _) in &mut compound.child_tags {
        match name.as_str() {
            "Name" => *name = "id".to_string(),
            "Properties" => *name = "properties".to_string(),
            _ => {}
        }
    }
}

fn state(tag: &mut NbtTag) {
    match tag {
        NbtTag::String(name) => {
            let mut state = NbtCompound::new();
            state.put_string("Name", core::mem::take(name));
            *tag = NbtTag::Compound(state);
        }
        NbtTag::Compound(compound) => {
            *compound = block_state(core::mem::replace(compound, NbtCompound::new()));
        }
        _ => {}
    }
}
