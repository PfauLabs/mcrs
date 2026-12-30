use mcrs_voxel::ColumnPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneratorSpawn {
    pub column: ColumnPos,
    pub height: i32,
}

impl GeneratorSpawn {
    #[must_use]
    pub const fn around(column: ColumnPos) -> Self {
        Self { column, height: 64 }
    }
}

impl Default for GeneratorSpawn {
    fn default() -> Self {
        Self::around(ColumnPos::new(0, 0))
    }
}
