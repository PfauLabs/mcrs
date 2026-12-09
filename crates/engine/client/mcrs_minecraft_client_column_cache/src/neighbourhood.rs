use std::sync::Arc;

use mcrs_voxel::ColumnPos;

use mcrs_minecraft_client_column::{Column, Columns, column_volume};
use mcrs_minecraft_volume::ColumnLayout;

pub struct Neighbourhood {
    extent: Option<ColumnLayout>,
    origin: ColumnPos,
    columns: [Option<Arc<Column>>; 9],
}

impl Neighbourhood {
    pub(crate) fn new(
        extent: Option<ColumnLayout>,
        origin: ColumnPos,
        columns: [Option<Arc<Column>>; 9],
    ) -> Neighbourhood {
        Neighbourhood {
            extent,
            origin,
            columns,
        }
    }
}

impl Columns for Neighbourhood {
    fn extent(&self) -> Option<ColumnLayout> {
        self.extent
    }

    #[inline]
    fn column(&self, sx: i32, sz: i32) -> Option<&Column> {
        let (dx, dz) = (sx - self.origin.x + 1, sz - self.origin.z + 1);
        if !(0..3).contains(&dx) || !(0..3).contains(&dz) {
            return None;
        }
        self.columns.get((dz * 3 + dx) as usize)?.as_deref()
    }
}

column_volume!(Neighbourhood);
