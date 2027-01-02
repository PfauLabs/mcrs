use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Deserialize;

use mcrs_minecraft_reports::ReportError;

use crate::constant_name;
use crate::error::KeysError;

pub const POTION_DEFINITIONS: &str = "assets/mcrs/registry_definition/potion.json";
pub const POTION_ENUM_FILE: &str = "crates/data/item/mcrs_minecraft_potion/src/potion_keys.rs";
pub const EFFECT_DEFINITIONS: &str = "assets/mcrs/registry_definition/mob_effect.json";
pub const EFFECT_ENUM_FILE: &str =
    "crates/data/entity/mcrs_minecraft_mob_effect_key/src/mob_effect_keys.rs";
pub const POTION: &str = "minecraft:potion";
pub const MOB_EFFECT: &str = "minecraft:mob_effect";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PotionDefinition {
    effects: Vec<Effect>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Effect {
    id: String,
    amplifier: u8,
    duration: i32,
    ambient: bool,
    show_particles: bool,
    show_icon: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectDefinition {
    color: u32,
}

fn variant(registry: &str, name: &str) -> Result<String, KeysError> {
    Ok(constant_name::variant(&constant_name::constant(
        registry, name,
    )?))
}

pub fn potion_effects_impl(json: &str) -> Result<String, KeysError> {
    let definitions: BTreeMap<String, PotionDefinition> =
        serde_json::from_str(json).map_err(|source| ReportError::Definitions {
            definitions: POTION_DEFINITIONS.to_owned(),
            source,
        })?;
    let mut out = String::from(
        "\nuse crate::PotionEffect;\n\
         use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;\n\n\
         impl Potion {\n\
         pub const fn effects(self) -> &'static [PotionEffect] {\n\
         match self {\n",
    );
    for (name, definition) in &definitions {
        push_effects_arm(&mut out, name, definition)?;
    }
    out.push_str("}\n}\n}\n");
    Ok(out)
}

fn push_effects_arm(
    out: &mut String,
    name: &str,
    definition: &PotionDefinition,
) -> Result<(), KeysError> {
    let potion = variant(POTION, name)?;
    let mut effects = String::new();
    for effect in &definition.effects {
        let kind = variant(MOB_EFFECT, &effect.id)?;
        let built = format!(
            "PotionEffect::new(MobEffect::{kind}, {}, {})",
            effect.amplifier, effect.duration
        );
        let overrides: String = [
            ("ambient", effect.ambient, false),
            ("show_particles", effect.show_particles, true),
            ("show_icon", effect.show_icon, true),
        ]
        .into_iter()
        .filter(|(_, stated, default)| stated != default)
        .map(|(field, stated, _)| format!("{field}: {stated}, "))
        .collect();
        let _ = if overrides.is_empty() {
            write!(effects, "{built}, ")
        } else {
            write!(effects, "PotionEffect {{ {overrides}..{built} }}, ")
        };
    }
    let _ = writeln!(out, "Self::{potion} => const {{ &[{effects}] }},");
    Ok(())
}

pub fn effect_colors_impl(json: &str) -> Result<String, KeysError> {
    let definitions: BTreeMap<String, EffectDefinition> =
        serde_json::from_str(json).map_err(|source| ReportError::Definitions {
            definitions: EFFECT_DEFINITIONS.to_owned(),
            source,
        })?;
    let mut out = String::from(
        "\nimpl MobEffect {\n\
         pub const fn color(self) -> u32 {\n\
         match self {\n",
    );
    for (name, definition) in &definitions {
        let effect = variant(MOB_EFFECT, name)?;
        let _ = writeln!(out, "Self::{effect} => {:#08X},", definition.color);
    }
    out.push_str("}\n}\n}\n");
    Ok(out)
}
