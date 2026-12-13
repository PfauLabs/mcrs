use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_heightmap::{ColumnHeightmapSet, HeightmapPredicates, build_column_heightmaps};

use crate::flat_settings::FlatSettings;

#[derive(Clone, Debug)]
pub struct FlatColumn {
    pub sections: Vec<Option<(BlockPalette, BiomePalette)>>,
    pub heightmaps: ColumnHeightmapSet,
}

impl FlatColumn {
    #[must_use]
    pub fn build(
        settings: &FlatSettings,
        y_sections: &[i32],
        predicates: &HeightmapPredicates,
    ) -> Option<Self> {
        let biomes = BiomePalette::homogeneous(settings.biome);
        let sections: Vec<_> = settings
            .layers
            .block_palettes(y_sections)
            .into_iter()
            .map(|blocks| Some((blocks, biomes.clone())))
            .collect();
        let heightmaps = build_column_heightmaps(&sections, y_sections, predicates)?;
        Some(Self {
            sections,
            heightmaps,
        })
    }
}
