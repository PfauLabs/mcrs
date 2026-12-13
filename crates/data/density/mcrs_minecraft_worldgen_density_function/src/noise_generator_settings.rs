use crate::density_function::DensityFunctionHolder;
use crate::noise_settings::NoiseSettings;
use crate::settings::ValueRange;
use mcrs_minecraft_block_predicate::block_state::BlockState;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ROOT_NAMES: [&str; 8] = [
    "temperature",
    "vegetation",
    "continents",
    "erosion",
    "depth",
    "ridges",
    "chunk_surface_level",
    "final_density",
];

pub const TEMPERATURE: usize = 0;
pub const VEGETATION: usize = 1;
pub const CONTINENTS: usize = 2;
pub const EROSION: usize = 3;
pub const DEPTH: usize = 4;
pub const RIDGES: usize = 5;
pub const CHUNK_SURFACE_LEVEL: usize = 6;
pub const FINAL_DENSITY: usize = 7;

pub const CLIMATE_ROOTS: [usize; 6] = [TEMPERATURE, VEGETATION, CONTINENTS, EROSION, DEPTH, RIDGES];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouterFunctions {
    pub temperature: DensityFunctionHolder,
    pub vegetation: DensityFunctionHolder,
    pub continents: DensityFunctionHolder,
    pub erosion: DensityFunctionHolder,
    pub depth: DensityFunctionHolder,
    pub ridges: DensityFunctionHolder,
    pub chunk_surface_level: DensityFunctionHolder,
    pub final_density: DensityFunctionHolder,
}

impl RouterFunctions {
    pub fn of_density(final_density: DensityFunctionHolder) -> Self {
        let zero = || DensityFunctionHolder::ZERO;
        RouterFunctions {
            temperature: zero(),
            vegetation: zero(),
            continents: zero(),
            erosion: zero(),
            depth: zero(),
            ridges: zero(),
            chunk_surface_level: zero(),
            final_density,
        }
    }

    pub fn roots(&self) -> [&DensityFunctionHolder; 8] {
        [
            &self.temperature,
            &self.vegetation,
            &self.continents,
            &self.erosion,
            &self.depth,
            &self.ridges,
            &self.chunk_surface_level,
            &self.final_density,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aquifers {
    pub barrier: DensityFunctionHolder,
    pub exclusion: DensityFunctionHolder,
    pub fluid_level_floodedness: DensityFunctionHolder,
    pub fluid_level_spread: DensityFunctionHolder,
    pub lava: DensityFunctionHolder,
    pub surface_level: DensityFunctionHolder,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DebugFunction {
    pub label: String,
    pub function: DensityFunctionHolder,
}

impl DebugFunction {
    pub fn new(label: &str, function: impl Into<DensityFunctionHolder>) -> Self {
        DebugFunction {
            label: label.to_string(),
            function: function.into(),
        }
    }
}

pub type SpawnTargetPoint = BTreeMap<ResourceLocationBuf, ValueRange>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "bevy", derive(bevy_asset::Asset, bevy_reflect::TypePath))]
pub struct NoiseGeneratorSettings {
    pub noise: NoiseSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_block: Option<BlockState>,
    pub default_fluid: BlockState,
    pub noise_router: RouterFunctions,
    pub material_rule: ResourceLocationBuf,
    pub spawn_target: Vec<SpawnTargetPoint>,
    pub sea_level: i32,
    pub disable_mob_generation: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aquifers: Option<Aquifers>,
    pub legacy_random_source: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub debug_functions: Vec<DebugFunction>,
}

impl mcrs_minecraft_resource::RegistryValue for NoiseGeneratorSettings {
    type Registry = mcrs_minecraft_worldgen_key::registry_keys::NoiseSettings;
}

mcrs_minecraft_registries::resolve_as_is!(NoiseGeneratorSettings);

impl NoiseGeneratorSettings {
    pub fn new(
        noise: NoiseSettings,
        default_fluid: BlockState,
        noise_router: RouterFunctions,
        material_rule: ResourceLocationBuf,
        sea_level: i32,
    ) -> Self {
        NoiseGeneratorSettings {
            noise,
            default_block: None,
            default_fluid,
            noise_router,
            material_rule,
            spawn_target: Vec::new(),
            sea_level,
            disable_mob_generation: false,
            aquifers: None,
            legacy_random_source: false,
            debug_functions: Vec::new(),
        }
    }
}
