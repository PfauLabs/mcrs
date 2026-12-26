use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_world_preset::chunk_generator::FlatChunkGenerator;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, DraftSection, PlanInputs};
use mcrs_voxel::ColumnPos;
use serde::{Deserialize, Serialize};

use crate::flat_settings::FlatSettings;
use crate::flat_settings_error::FlatSettingsError;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FlatGenerator(pub FlatChunkGenerator);

impl ColumnGenerator for FlatGenerator {
    const TYPE: ResourceLocation<'static> = rl!("minecraft:flat");

    type Plan = Vec<DraftSection>;
    type Error = FlatSettingsError;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<Vec<DraftSection>, FlatSettingsError> {
        let settings = FlatSettings::read(&self.0, inputs.blocks, inputs.registries)?;
        let biomes = BiomePalette::homogeneous(settings.biome);
        Ok(settings
            .layers
            .block_palettes(inputs.layout)
            .into_iter()
            .map(|blocks| Some((blocks, biomes.clone())))
            .collect())
    }

    fn column(plan: &Vec<DraftSection>, _: ColumnPos, out: &mut ColumnDraft) {
        for (section_y, section) in out.layout().section_ys().zip(plan) {
            if let Some((blocks, biomes)) = section {
                out.set_section(section_y, blocks.clone(), biomes.clone());
            }
        }
    }
}
