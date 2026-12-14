use core::num::NonZeroU32;
use glam::IVec3;
use mcrs_minecraft_noise::sample_grid::GridStep;
use mcrs_minecraft_numeric::Divisor;

const COLUMN_WIDTH: Divisor<NonZeroU32> = Divisor::positive(16).unwrap();

#[derive(Clone, Copy)]
pub(crate) struct VeinGrid {
    step: GridStep,
    size: IVec3,
}

impl VeinGrid {
    pub(crate) fn cells(step: GridStep, height: NonZeroU32) -> Option<Self> {
        let height = i32::try_from(height.get()).ok()?;
        let width = COLUMN_WIDTH.get();
        if step.x.floor_mod(width) != 0
            || step.z.floor_mod(width) != 0
            || step.y.floor_mod(height) != 0
        {
            return None;
        }
        Some(Self {
            step,
            size: IVec3::new(width, height, width) / step.to_ivec3(),
        })
    }

    pub(crate) fn column(height: NonZeroU32) -> Option<Self> {
        let height = Divisor::positive(i32::try_from(height.get()).ok()?)?;
        Some(Self {
            step: GridStep {
                x: COLUMN_WIDTH,
                y: height,
                z: COLUMN_WIDTH,
            },
            size: IVec3::ONE,
        })
    }

    #[inline]
    pub(crate) fn cell(&self) -> IVec3 {
        self.step.to_ivec3()
    }

    #[inline]
    pub(crate) fn step(&self) -> GridStep {
        self.step
    }

    #[inline]
    pub(crate) fn size(&self) -> IVec3 {
        self.size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_grid_needs_a_positive_cell_that_tiles_the_column() {
        let cases = [
            (IVec3::new(4, 8, 4), 384, Some(IVec3::new(4, 48, 4))),
            (IVec3::new(0, 8, 0), 384, None),
            (IVec3::new(4, 0, 4), 384, None),
            (IVec3::new(-4, 8, -4), 384, None),
            (IVec3::new(3, 8, 3), 384, None),
            (IVec3::new(4, 5, 4), 384, None),
        ];
        for (cell, height, size) in cases {
            let height = NonZeroU32::new(height).unwrap();
            assert_eq!(
                GridStep::of(cell)
                    .and_then(|step| VeinGrid::cells(step, height))
                    .map(|grid| grid.size()),
                size,
                "{cell} over {height}"
            );
        }
    }
}
