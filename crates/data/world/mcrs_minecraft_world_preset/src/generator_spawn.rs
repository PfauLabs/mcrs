use mcrs_voxel::{BlockPos, ColumnPos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneratorSpawn {
    Around { column: ColumnPos, height: i32 },
    At(BlockPos),
}

impl GeneratorSpawn {
    #[must_use]
    pub const fn around(column: ColumnPos) -> Self {
        Self::Around { column, height: 64 }
    }
}

impl Default for GeneratorSpawn {
    fn default() -> Self {
        Self::around(ColumnPos::new(0, 0))
    }
}
