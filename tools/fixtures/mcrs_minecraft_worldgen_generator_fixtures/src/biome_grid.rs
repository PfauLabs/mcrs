use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_seed_map::{
    BiomeBuffers, BiomeWindow, ClimateBox, ClimateSampleError, MultiNoiseBiomeTable,
    with_column_window,
};
use mcrs_voxel::ColumnPos;

pub struct BiomeGrid {
    pub volume: SampleGrid,
    pub ids: Vec<u8>,
}

impl BiomeGrid {
    #[must_use]
    pub fn from_window(window: BiomeWindow<'_>) -> Self {
        let volume = window.volume();
        let size = volume.size();
        let mut ids = Vec::with_capacity(volume.point_count());
        for z in 0..size.z {
            for x in 0..size.x {
                for y in 0..size.y {
                    ids.push(window.get(x, y, z));
                }
            }
        }
        Self { volume, ids }
    }

    #[must_use]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        self.ids[self.volume.index_unchecked(x, y, z)]
    }

    #[must_use]
    pub fn window(&self) -> BiomeWindow<'_> {
        BiomeWindow::new(self.volume, self.volume, 0, 0, &self.ids)
    }
}

pub fn multi_noise_grid(
    noise_router: &NoiseRouter,
    table: &MultiNoiseBiomeTable,
    climate: Option<&ClimateBox>,
    col: ColumnPos,
    layout: ColumnLayout,
    buffers: &mut BiomeBuffers,
) -> Result<BiomeGrid, ClimateSampleError> {
    let copy = BiomeGrid::from_window;
    with_column_window(noise_router, table, climate, col, layout, buffers, copy)
}
