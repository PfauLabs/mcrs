use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use tracing::error;

use crate::flat_layers::{FlatLayer, FlatLayers};
use crate::flat_settings_error::FlatSettingsError;
use crate::flat_settings_file::{FALLBACK_BIOME, FlatLayerFile, FlatSettingsFile, MAX_HEIGHT};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatSettings {
    pub layers: FlatLayers,
    pub biome: u8,
}

impl FlatSettings {
    pub fn read(
        file: &FlatSettingsFile,
        blocks: &BlockDefinitions,
        registries: &Registries,
    ) -> Result<Self, FlatSettingsError> {
        Ok(Self {
            layers: read_layers(&file.layers, blocks)?,
            biome: read_biome(&file.biome, registries)?,
        })
    }
}

fn read_layers(
    files: &[FlatLayerFile],
    blocks: &BlockDefinitions,
) -> Result<FlatLayers, FlatSettingsError> {
    let mut layers = Vec::with_capacity(files.len());
    let mut sum: u32 = 0;
    for FlatLayerFile { block, height } in files {
        let height = u32::try_from(height.0).map_err(|_| FlatSettingsError::HeightSum)?;
        sum = sum
            .checked_add(height)
            .filter(|&sum| sum <= MAX_HEIGHT.unsigned_abs())
            .ok_or(FlatSettingsError::HeightSum)?;
        let state = blocks
            .default_state(block.as_str())
            .ok_or_else(|| FlatSettingsError::Block(block.clone()))?;
        layers.push(FlatLayer { state, height });
    }
    Ok(FlatLayers::new(layers))
}

fn read_biome(
    name: &ResourceLocationBuf,
    registries: &Registries,
) -> Result<u8, FlatSettingsError> {
    let biomes = registries
        .registry::<BiomeFile>()
        .ok_or(FlatSettingsError::NoBiomeRegistry)?;
    let named = biomes.by_name(name);
    if named.is_none() {
        error!(
            biome = %name,
            "a flat generator names an unknown biome; it uses minecraft:plains"
        );
    }
    let biome = named
        .or_else(|| biomes.by_name(FALLBACK_BIOME))
        .ok_or(FlatSettingsError::NoFallbackBiome)?;
    biome
        .narrow()
        .map_err(|_| FlatSettingsError::BiomeId(biome.number()))
}
