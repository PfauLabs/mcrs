use crate::biome_window::BiomeWindow;
use mcrs_minecraft_noise::sample_grid::SampleGrid;

pub struct BiomeGrid {
    pub volume: SampleGrid,
    pub ids: Vec<u8>,
}

impl BiomeGrid {
    #[must_use]
    pub fn from_window(window: BiomeWindow<'_>) -> Self {
        let volume = window.volume();
        let size = volume.size();
        let mut ids = Vec::with_capacity(volume.len());
        for z in 0..size.z {
            for x in 0..size.x {
                for y in 0..size.y {
                    ids.push(window.get(x, y, z));
                }
            }
        }
        Self { volume, ids }
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        let index = self.volume.index_unchecked(x, y, z);
        self.ids.get(index).copied().unwrap_or_default()
    }

    #[must_use]
    pub fn window(&self) -> BiomeWindow<'_> {
        BiomeWindow::new(self.volume, self.volume, 0, 0, &self.ids)
    }
}
