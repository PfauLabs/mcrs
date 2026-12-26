use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_world_preset::chunk_generator::GeneratorSettings;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, PlanInputs, ReadyColumn};
use mcrs_voxel::ColumnPos;
use serde::{Deserialize, Serialize};

use crate::flat_settings::FlatSettings;
use crate::flat_settings_error::FlatSettingsError;
use crate::flat_settings_file::FlatSettingsFile;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatGenerator {
    pub settings: FlatSettingsFile,
}

impl GeneratorSettings for FlatGenerator {
    const TYPE: ResourceLocation<'static> = rl!("minecraft:flat");
}

impl ColumnGenerator for FlatGenerator {
    type Plan = ReadyColumn;
    type Error = FlatSettingsError;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<ReadyColumn, FlatSettingsError> {
        let settings = FlatSettings::read(&self.settings, inputs.blocks, inputs.registries)?;
        let biomes = BiomePalette::homogeneous(settings.biome);
        let palettes = settings.layers.block_palettes(inputs.layout);
        Ok(inputs.ready_column(|draft| {
            for (section_y, blocks) in draft.layout().section_ys().zip(palettes) {
                draft.set_section(section_y, blocks, biomes.clone());
            }
        })?)
    }

    fn column(plan: &ReadyColumn, _: ColumnPos, out: &mut ColumnDraft) {
        out.copy(plan);
    }
}
