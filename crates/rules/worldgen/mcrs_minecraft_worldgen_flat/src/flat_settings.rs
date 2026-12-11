use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};
use mcrs_minecraft_world_preset::chunk_generator::FlatChunkGenerator;
use serde::Deserialize;
use tracing::error;

use crate::flat_layers::{FlatLayer, FlatLayers};
use crate::flat_settings_error::FlatSettingsError;

const MAX_HEIGHT: u32 = 4064;
const FALLBACK_BIOME: ResourceLocation<'static> = rl!("minecraft:plains");

#[derive(Deserialize)]
struct SettingsShape {
    layers: Vec<LayerShape>,
    #[serde(default)]
    biome: Option<String>,
}

#[derive(Deserialize)]
struct LayerShape {
    block: String,
    height: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatSettings {
    pub layers: FlatLayers,
    pub biome: u8,
}

impl FlatSettings {
    pub fn read(
        generator: &FlatChunkGenerator,
        blocks: &BlockDefinitions,
        registries: &Registries,
    ) -> Result<Self, FlatSettingsError> {
        let shape: SettingsShape = mcrs_minecraft_nbt_serde::from_tag(generator.settings.clone())
            .map_err(|error| FlatSettingsError::Shape(error.to_string()))?;
        let layers = read_layers(&shape.layers, blocks)?;
        let biome = read_biome(shape.biome.as_deref(), registries)?;
        Ok(Self { layers, biome })
    }
}

fn read_layers(
    shapes: &[LayerShape],
    blocks: &BlockDefinitions,
) -> Result<FlatLayers, FlatSettingsError> {
    let mut layers = Vec::with_capacity(shapes.len());
    let mut sum: u32 = 0;
    for shape in shapes {
        let height = u32::try_from(shape.height)
            .ok()
            .filter(|&height| height <= MAX_HEIGHT)
            .ok_or(FlatSettingsError::Height(shape.height))?;
        sum = sum
            .checked_add(height)
            .filter(|&sum| sum <= MAX_HEIGHT)
            .ok_or(FlatSettingsError::HeightSum)?;
        let state = ResourceLocationBuf::read(&shape.block)
            .ok()
            .and_then(|block| blocks.default_state(block.as_str()))
            .ok_or_else(|| FlatSettingsError::Block(shape.block.clone()))?;
        layers.push(FlatLayer { state, height });
    }
    Ok(FlatLayers::new(layers))
}

fn read_biome(name: Option<&str>, registries: &Registries) -> Result<u8, FlatSettingsError> {
    let biomes = registries
        .registry::<BiomeFile>()
        .ok_or(FlatSettingsError::NoBiomeRegistry)?;
    let named = name
        .and_then(|name| ResourceLocation::read(name).ok())
        .and_then(|name| biomes.by_name(name));
    if named.is_none() {
        log_fallback(name);
    }
    let biome = named
        .or_else(|| biomes.by_name(FALLBACK_BIOME))
        .ok_or(FlatSettingsError::NoFallbackBiome)?;
    biome
        .narrow()
        .map_err(|_| FlatSettingsError::BiomeId(biome.number()))
}

fn log_fallback(name: Option<&str>) {
    if let Some(name) = name {
        error!(
            biome = name,
            "a flat generator names an unknown biome; it uses minecraft:plains"
        );
    } else {
        error!("a flat generator names no biome; it uses minecraft:plains");
    }
}
