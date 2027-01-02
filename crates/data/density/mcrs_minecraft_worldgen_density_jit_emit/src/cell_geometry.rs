use mcrs_minecraft_noise::sample_grid::GridStep;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CellGeometry {
    pub cell_xz: i32,
    pub cell_y: i32,
    pub min_y: i32,
    pub rows: i32,
    step: GridStep,
}

impl CellGeometry {
    pub fn new(cell: GridStep, min_y: i32, height: u32) -> Option<Self> {
        let height = i32::try_from(height).ok()?;
        let (cell_xz, cell_y) = (cell.x.get(), cell.y.get());
        if cell.x != cell.z || height % cell_y != 0 {
            return None;
        }
        Some(Self {
            cell_xz,
            cell_y,
            min_y,
            rows: height / cell_y + 1,
            step: cell,
        })
    }

    #[inline]
    pub fn step(self) -> GridStep {
        self.step
    }

    #[inline]
    pub(crate) fn row_y(self, row: i32) -> i32 {
        self.min_y + self.cell_y * row
    }
}
