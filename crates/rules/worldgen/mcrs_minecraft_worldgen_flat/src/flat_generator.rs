use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_nbt::Error as ReadError;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_world_preset::chunk_generator::{
    ChunkGenerator, FlatChunkGenerator, GeneratorSettings,
};
use mcrs_minecraft_world_preset::{FlatSettings, GeneratorSpawn};
use mcrs_minecraft_worldgen_column::{
    ColumnDraft, ColumnGenerator, PlanInputs, ReadyColumn, ReadyColumnError,
};
use mcrs_minecraft_worldgen_key::biome_keys::PLAINS;
use mcrs_voxel::ColumnPos;
use serde::{Deserialize, Serialize};
use tracing::error;

use crate::flat_layers::{StateLayer, block_palettes};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlatGenerator {
    pub settings: FlatSettings,
}

impl GeneratorSettings for FlatGenerator {
    const TYPE: ResourceLocation<'static> = rl!("minecraft:flat");

    fn into_chunk_generator(self) -> Result<ChunkGenerator, ReadError> {
        Ok(ChunkGenerator::Flat(FlatChunkGenerator {
            settings: self.settings,
        }))
    }

    fn from_chunk_generator(generator: &ChunkGenerator) -> Result<Self, ReadError> {
        match generator {
            ChunkGenerator::Flat(flat) => Ok(Self {
                settings: flat.settings.clone(),
            }),
            _ => Err(ReadError::SerdeError(
                "the settings are not those of a flat generator".to_owned(),
            )),
        }
    }
}

impl ColumnGenerator for FlatGenerator {
    type Plan = ReadyColumn;
    type Error = ReadyColumnError;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<ReadyColumn, ReadyColumnError> {
        let biome = inputs
            .biome(self.settings.biome.as_location())
            .or_else(|error| {
                error!(%error, "a flat generator uses {} in its place", PLAINS.location());
                inputs.biome(PLAINS.location())
            })?;
        let biomes = BiomePalette::homogeneous(biome);
        let layers: Vec<_> = (self.settings.layers.as_slice().iter())
            .map(|layer| StateLayer {
                state: inputs.blocks.default_state_of(layer.block.id()),
                height: layer.height.0,
            })
            .collect();
        let palettes = block_palettes(&layers, inputs.layout);
        inputs.ready_column(|draft| {
            for (section_y, blocks) in draft.layout().section_ys().zip(palettes) {
                draft.set_section(section_y, blocks, biomes.clone());
            }
        })
    }

    fn spawn(&self, _: &ReadyColumn, layout: ColumnLayout) -> GeneratorSpawn {
        let layers = self.settings.layers.as_slice().iter();
        let filled: i32 = layers.map(|layer| layer.height.0).sum();
        let limit = i32::try_from(layout.height().get()).unwrap_or(i32::MAX);
        GeneratorSpawn {
            column: ColumnPos::new(0, 0),
            height: layout.min_y().saturating_add(filled.min(limit)),
        }
    }

    fn sea_level(&self, _: &ReadyColumn) -> i32 {
        -63
    }

    fn column(plan: &ReadyColumn, _: ColumnPos, out: &mut ColumnDraft) {
        out.copy(plan);
    }
}
