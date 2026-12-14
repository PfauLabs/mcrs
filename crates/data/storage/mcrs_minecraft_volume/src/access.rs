use mcrs_voxel::{BlockPos, BoundingBox, SectionPos};

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Access {
    Outside,
    Unloaded,
    Foreign,
    Read,
    Write,
}

impl Access {
    pub const fn meet(self, other: Self) -> Self {
        if (self as u8) <= (other as u8) {
            self
        } else {
            other
        }
    }

    pub const fn check_read(self) -> Result<(), Unavailable> {
        match self {
            Access::Read | Access::Write => Ok(()),
            Access::Foreign => Err(Unavailable::Foreign),
            Access::Unloaded => Err(Unavailable::Unloaded),
            Access::Outside => Err(Unavailable::Outside),
        }
    }

    pub const fn check_write(self) -> Result<(), Denied> {
        match self {
            Access::Write => Ok(()),
            Access::Read => Err(Denied::ReadOnly),
            Access::Foreign => Err(Denied::Foreign),
            Access::Unloaded => Err(Denied::Unloaded),
            Access::Outside => Err(Denied::Outside),
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, thiserror::Error)]
pub enum Unavailable {
    #[error("outside the volume")]
    Outside,
    #[error("section not loaded")]
    Unloaded,
    #[error("section held by another writer")]
    Foreign,
}

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, thiserror::Error)]
pub enum Denied {
    #[error("outside the volume")]
    Outside,
    #[error("section not loaded")]
    Unloaded,
    #[error("section held by another writer")]
    Foreign,
    #[error("section is read-only here")]
    ReadOnly,
}

impl From<Unavailable> for Denied {
    fn from(why: Unavailable) -> Self {
        match why {
            Unavailable::Outside => Denied::Outside,
            Unavailable::Unloaded => Denied::Unloaded,
            Unavailable::Foreign => Denied::Foreign,
        }
    }
}

pub trait Volume {
    fn bounds(&self) -> BoundingBox;

    fn access(&self, section: SectionPos) -> Access;

    fn column_layout(&self) -> Option<ColumnLayout> {
        None
    }

    #[inline]
    fn contains(&self, pos: BlockPos) -> bool {
        within(self.bounds(), pos)
    }
}

pub(crate) fn within(bounds: BoundingBox, pos: BlockPos) -> bool {
    (bounds.min.cmple(*pos) & pos.cmple(*bounds.max)).all()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ColumnLayout {
    pub min_section_y: i32,
    pub sections: u32,
}

impl ColumnLayout {
    pub const fn min_y(self) -> i32 {
        self.min_section_y.saturating_mul(SectionPos::SIZE as i32)
    }

    pub const fn height(self) -> u32 {
        self.sections.saturating_mul(SectionPos::SIZE as u32)
    }

    pub const fn contains_section_y(self, section_y: i32) -> bool {
        let offset = (section_y as i64).wrapping_sub(self.min_section_y as i64);
        offset >= 0 && offset < self.sections as i64
    }
}
