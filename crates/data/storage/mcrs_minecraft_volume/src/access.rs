use core::num::NonZeroU32;
use core::ops::{Range, RangeInclusive};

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

    fn block_ys(&self) -> RangeInclusive<i32> {
        let bounds = self.bounds();
        bounds.min.y..=bounds.max.y
    }
}

pub(crate) fn within(bounds: BoundingBox, pos: BlockPos) -> bool {
    (bounds.min.cmple(*pos) & pos.cmple(*bounds.max)).all()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ColumnLayout {
    min_section_y: i32,
    sections: NonZeroU32,
}

const SECTION_HEIGHT: NonZeroU32 = NonZeroU32::MIN.saturating_add(SectionPos::SIZE as u32 - 1);

impl ColumnLayout {
    pub const fn new(min_section_y: i32, sections: u32) -> Option<Self> {
        let Some(sections) = NonZeroU32::new(sections) else {
            return None;
        };
        let Some(end_section_y) = min_section_y.checked_add_unsigned(sections.get()) else {
            return None;
        };
        if min_section_y.checked_mul(SectionPos::SIZE as i32).is_none()
            || end_section_y.checked_mul(SectionPos::SIZE as i32).is_none()
        {
            return None;
        }
        Some(Self {
            min_section_y,
            sections,
        })
    }

    pub const fn min_section_y(self) -> i32 {
        self.min_section_y
    }

    pub const fn sections(self) -> NonZeroU32 {
        self.sections
    }

    pub const fn section_ys(self) -> Range<i32> {
        self.min_section_y
            ..self
                .min_section_y
                .saturating_add_unsigned(self.sections.get())
    }

    pub const fn max_section_y(self) -> i32 {
        self.section_ys().end.saturating_sub(1)
    }

    pub const fn min_y(self) -> i32 {
        self.min_section_y.saturating_mul(SectionPos::SIZE as i32)
    }

    pub const fn height(self) -> NonZeroU32 {
        self.sections.saturating_mul(SECTION_HEIGHT)
    }

    pub const fn contains_section_y(self, section_y: i32) -> bool {
        let offset = (section_y as i64).wrapping_sub(self.min_section_y as i64);
        offset >= 0 && offset < self.sections.get() as i64
    }

    pub fn index_of(self, section_y: i32) -> Option<usize> {
        if !self.contains_section_y(section_y) {
            return None;
        }
        usize::try_from(section_y.abs_diff(self.min_section_y)).ok()
    }
}
