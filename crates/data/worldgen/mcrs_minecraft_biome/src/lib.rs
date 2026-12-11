pub mod biome_climate;
pub mod climate;
pub mod generation;
pub mod overworld_preset;
pub mod parameter_list;
pub mod quart_pos;
pub mod source;
pub mod zoom;

pub use generation::DecorationStep;

use serde::{Deserialize, Serialize};

use mcrs_minecraft_codec::{HexRgb, is_default};
use mcrs_minecraft_resource::RegistryValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemperatureModifier {
    None,
    Frozen,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Biome {
    pub temperature: f32,
    pub downfall: f32,
    pub has_precipitation: bool,
    pub temperature_modifier: Option<TemperatureModifier>,
    pub effects: BiomeEffects,
}

impl RegistryValue for Biome {
    type Registry = mcrs_minecraft_worldgen_key::registry_keys::Biome;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrassColorModifier {
    #[default]
    None,
    DarkForest,
    Swamp,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BiomeEffects {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water_color: Option<HexRgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foliage_color: Option<HexRgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grass_color: Option<HexRgb>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub grass_color_modifier: GrassColorModifier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dry_foliage_color: Option<HexRgb>,
}

mcrs_minecraft_registries::resolve_as_is!(
    crate::parameter_list::MultiNoiseBiomeSourceParameterList
);
