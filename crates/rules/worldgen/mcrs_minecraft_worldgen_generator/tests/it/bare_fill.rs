use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen::beard::Beard;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_seed_map::{BiomeBuffers, ClimateSampleError};
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::{DensityBuffers, FillCache, FilledColumn};
use mcrs_voxel::ColumnPos;

pub(crate) fn fill_bare<'a>(
    column: &mut ColumnBlocks,
    col: ColumnPos,
    layout: ColumnLayout,
    terrain: &'a NoiseTerrain,
    cells: &'a mut AquiferCells,
    beard: Option<&Beard>,
    fluid: &'a mut Workspace,
) -> Result<FilledColumn<'a>, ClimateSampleError> {
    FillCache::default().fill_column_dense_any(
        column,
        col.x,
        col.z,
        layout,
        terrain,
        cells,
        &mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::plains_biomes(),
        None,
        beard,
        &mut DensityBuffers::default(),
        fluid,
        &mut BiomeBuffers::default(),
    )
}
