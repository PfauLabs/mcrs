use glam::IVec3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CellGeometry {
    pub cell_xz: i32,
    pub cell_y: i32,
    pub min_y: i32,
    pub rows: i32,
}

impl CellGeometry {
    pub fn new(cell: IVec3, min_y: i32, height: u32) -> Option<Self> {
        let height = i32::try_from(height).ok()?;
        if cell.x != cell.z || cell.x <= 0 || cell.y <= 0 || height % cell.y != 0 {
            return None;
        }
        Some(Self {
            cell_xz: cell.x,
            cell_y: cell.y,
            min_y,
            rows: height / cell.y + 1,
        })
    }

    #[inline]
    pub fn step(self) -> IVec3 {
        IVec3::new(self.cell_xz, self.cell_y, self.cell_xz)
    }

    #[inline]
    pub fn row_y(self, row: i32) -> i32 {
        self.min_y + self.cell_y * row
    }
}
