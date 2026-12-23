use std::fmt;

use mcrs_minecraft_anvil::ChunkError;
use mcrs_minecraft_region_file::RegionErrorKind;
use mcrs_voxel::ColumnPos;

use crate::RegionDiskError;

#[derive(Debug, thiserror::Error)]
pub enum ColumnDamage {
    #[error("{0}")]
    Record(RegionErrorKind<ChunkError>),
    #[error("{0}")]
    Content(Box<RegionDiskError>),
}

#[derive(Debug, thiserror::Error)]
#[error("column {}, {}: {damage}", column.x, column.z)]
pub struct DamagedColumn {
    pub column: ColumnPos,
    pub damage: ColumnDamage,
}

#[derive(Debug)]
pub struct RegionDamage(pub Vec<DamagedColumn>);

impl fmt::Display for RegionDamage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, damaged) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{damaged}")?;
        }
        Ok(())
    }
}
