use mcrs_minecraft_noise::sample_grid::SampleGrid;

#[derive(Clone, Copy)]
pub struct BiomeWindow<'a> {
    volume: SampleGrid,
    storage: SampleGrid,
    offset_x: i32,
    offset_z: i32,
    ids: &'a [u8],
}

impl<'a> BiomeWindow<'a> {
    pub(crate) fn new(
        volume: SampleGrid,
        storage: SampleGrid,
        offset_x: i32,
        offset_z: i32,
        ids: &'a [u8],
    ) -> Self {
        Self {
            volume,
            storage,
            offset_x,
            offset_z,
            ids,
        }
    }

    #[must_use]
    pub fn volume(&self) -> SampleGrid {
        self.volume
    }

    #[inline]
    #[must_use]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        let at = self
            .storage
            .index_unchecked(x + self.offset_x, y, z + self.offset_z);
        self.ids.get(at).copied().unwrap_or_default()
    }
}
