use alloc::format;
use alloc::string::{String, ToString};
use mcrs_minecraft_text::field_name::COMPONENTS;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::any_uuid;
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, Hovers, KeySubstitute, ObjectContent, apply_block_rules, child_mut, direct_sound,
};
use mcrs_minecraft_protocol_translation_rules::{same_key, source_only_sound};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use mcrs_minecraft_environment_key::environment_attribute_keys::{
    ENVIRONMENT_ATTRIBUTE_776, ENVIRONMENT_ATTRIBUTE_777, EnvironmentAttribute,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_776, DATA_COMPONENT_TYPE_777,
};
use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_776;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;

pub(crate) const DARKER_TRIM_ASSETS: [&str; 5] = ["iron", "netherite", "copper", "gold", "diamond"];

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
};

const AIR: &str = "minecraft:air";
const SIMPLE_STATE_PROVIDER: &str = "minecraft:simple_state_provider";
const TINTED_LEAVES: &str = "minecraft:tinted_leaves";
const TRIM_MATERIAL: &str = "minecraft:trim_material";
const INSTRUMENT: &str = "minecraft:instrument";
const ENCHANTMENT: &str = "minecraft:enchantment";
const BIOME: &str = "minecraft:worldgen/biome";
const MAP_DECORATION_TYPE: &str = "minecraft:map_decoration_type";
const REMOVED: char = '!';
const ATTACK_ANIMATION: &str = "minecraft:attack_animation";
const SWING_ANIMATION: &str = "minecraft:swing_animation";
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
        ENCHANTMENT => enchantment(body),
        _ => {}
    }
    removed.degraded = removed.degraded.saturating_add(keys(body, Preferred::Item));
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
    let listed = attributes.child_tags.len();
    attributes
        .child_tags
        .retain(|(name, _)| !source_only_attribute(name));
    let pruned = listed.saturating_sub(attributes.child_tags.len());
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
    u64::try_from(pruned).unwrap_or(u64::MAX)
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

pub(crate) fn keys(tag: &mut NbtTag, hint: Preferred) -> u64 {
    let mut dropped = 0u64;
    match tag {
        NbtTag::Compound(compound) => {
            poplar_leaves(compound);
            apply_block_rules(compound, &BLOCK_RULES);
            let item = compound
                .get(COMPONENTS)
                .and(compound.get_string(ID))
                .map(ToString::to_string)
                .unwrap_or_default();
            for (name, child) in &mut compound.child_tags {
                let lost = match child {
                    NbtTag::String(key)
                        if name != "sound_id" && source_only_sound(&SOURCE_ONLY_SOUNDS, key) =>
                    {
                        *child = direct_sound(core::mem::take(key));
                        0
                    }
                    NbtTag::String(key) => {
                        substitute(preferred(name), key);
                        0
                    }
                    NbtTag::Compound(components) if name == COMPONENTS => {
                        hover_components(&item, components)
                    }
                    _ => keys(child, preferred(name)),
                };
                dropped = dropped.saturating_add(lost);
            }
        }
        NbtTag::List(list) => {
            let direct = list.iter().any(|child| match child {
                NbtTag::String(key) => source_only_sound(&SOURCE_ONLY_SOUNDS, key),
                _ => false,
            });
            for child in list {
                match child {
                    NbtTag::String(key) => {
                        substitute(hint, key);
                        if direct {
                            *child = direct_sound(core::mem::take(key));
                        }
                    }
                    _ => dropped = dropped.saturating_add(keys(child, hint)),
                }
            }
        }
        NbtTag::String(key) => substitute(hint, key),
        _ => {}
    }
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

fn hover_item(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, hover_components)
}

fn hover_components(item: &str, components: &mut NbtCompound) -> u64 {
    for (key, _) in &mut components.child_tags {
        let (removed, name) = match key.strip_prefix(REMOVED) {
            Some(name) => ("!", name),
            None => ("", key.as_str()),
        };
        if same_key(name, ATTACK_ANIMATION) {
            *key = format!("{removed}{SWING_ANIMATION}");
        }
    }
    let mut dropped = 0u64;
    components.child_tags.retain(|(key, _)| {
        let name = key.strip_prefix(REMOVED).unwrap_or(key);
        if !source_only_component(name) {
            return true;
        }
        if COMPONENT_DEFAULTS_776.counted(item, key) {
            dropped = dropped.saturating_add(1);
        }
        false
    });
    for (_, value) in &mut components.child_tags {
        dropped = dropped.saturating_add(keys(value, Preferred::Item));
    }
    dropped
}

fn source_only_component(key: &str) -> bool {
    let named = |known: &[&str]| known.iter().any(|known| same_key(known, key));
    named(DATA_COMPONENT_TYPE_777.names()) && !named(DATA_COMPONENT_TYPE_776.names())
}

fn source_only_attribute(name: &str) -> bool {
    EnvironmentAttribute::read(name).is_some_and(|key| {
        ENVIRONMENT_ATTRIBUTE_777.id(key).is_some() && ENVIRONMENT_ATTRIBUTE_776.id(key).is_none()
    })
}
