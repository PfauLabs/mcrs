mod dimension_type_773;

pub use dimension_type_773::{
    Effects773, NETHER_FIXED_TIME_773, OTHER_FIXED_TIME_773, VanillaFlags773, natural_773,
    vanilla_flags_773,
};

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::CardinalLight;
use mcrs_minecraft_registries::IdSet;
use mcrs_minecraft_resource::RegistryValue;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_value_provider::IntProvider;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub struct DimensionType {
    pub has_skylight: bool,
    pub has_ceiling: bool,
    pub has_ender_dragon_fight: bool,
    pub coordinate_scale: f64,
    pub min_y: i32,
    pub height: u32,
    pub logical_height: u32,
    pub infiniburn: IdSet<Block>,
    pub ambient_light: f32,
    pub monster_spawn_block_light_limit: u32,
    pub monster_spawn_light_level: IntProvider,
    pub skybox: Skybox,
    pub cardinal_light: CardinalLight,
    pub has_fixed_time: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dimension {
    pub dimension_type: Id<mcrs_minecraft_dimension_key::registry_keys::DimensionType>,
}

impl RegistryValue for Dimension {
    type Registry = mcrs_minecraft_dimension_key::registry_keys::Dimension;
}

impl RegistryValue for DimensionType {
    type Registry = mcrs_minecraft_dimension_key::registry_keys::DimensionType;
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Skybox {
    #[default]
    #[serde(rename = "overworld")]
    Overworld,
    #[serde(rename = "none")]
    None,
    #[serde(rename = "end")]
    End,
}
