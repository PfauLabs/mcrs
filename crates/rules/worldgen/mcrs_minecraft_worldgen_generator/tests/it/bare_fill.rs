use mcrs_minecraft_worldgen::beard::Beard;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;
use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::{
    DensityBuffers, FillCache, FilledColumn, fill_column_dense_any,
};
use mcrs_voxel::ColumnPos;

pub(crate) fn fill_bare<'a>(
    column: &mut ColumnBlocks,
    col: ColumnPos,
    y_sections: &[i32],
    terrain: &'a NoiseTerrain,
    cells: &'a mut AquiferCells,
    beard: Option<&Beard>,
    fluid: &'a mut Workspace,
) -> FilledColumn<'a> {
    fill_column_dense_any(
        column,
        col.x,
        col.z,
        y_sections,
        terrain,
        cells,
        &ColumnBiomes::None,
        None,
        beard,
        &mut FillCache::default(),
        &mut DensityBuffers::default(),
        fluid,
        &mut BiomeBuffers::default(),
    )
}
