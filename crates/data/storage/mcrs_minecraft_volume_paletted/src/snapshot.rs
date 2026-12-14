use std::sync::Arc;

use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

use mcrs_minecraft_volume::{
    Access, BlockVolume, ColumnLayout, SectionBox, SectionVolume, Unavailable, VisitOrder, Volume,
};

use crate::paletted::PalettedSection;

pub type SharedSection = Arc<VoxelPalette<BlockStateId, { SectionPos::SIZE }>>;

#[derive(Clone, Debug)]
pub struct Snapshot {
    area: SectionBox,
    layout: Option<ColumnLayout>,
    width: usize,
    depth: usize,
    sections: Box<[Result<SharedSection, Unavailable>]>,
}

fn extent(lo: i32, hi: i32) -> usize {
    usize::try_from(i64::from(hi).wrapping_sub(i64::from(lo)).wrapping_add(1)).unwrap_or(0)
}

impl Snapshot {
    pub fn take<F>(area: SectionBox, layout: Option<ColumnLayout>, section: F) -> Self
    where
        F: FnMut(SectionPos) -> Result<SharedSection, Unavailable>,
    {
        Self {
            area,
            layout,
            width: extent(area.min.x, area.max.x),
            depth: extent(area.min.z, area.max.z),
            sections: area.iter(VisitOrder::SectionMajor).map(section).collect(),
        }
    }

    pub fn shared(&self, at: SectionPos) -> Result<&SharedSection, Unavailable> {
        match self
            .sections
            .get(self.index(at).ok_or(Unavailable::Outside)?)
        {
            Some(Ok(section)) => Ok(section),
            Some(Err(why)) => Err(*why),
            None => Err(Unavailable::Outside),
        }
    }

    fn index(&self, at: SectionPos) -> Option<usize> {
        if !self.area.contains(at) {
            return None;
        }
        let offset =
            |at: i32, min: i32| usize::try_from(i64::from(at).wrapping_sub(i64::from(min))).ok();
        let (x, y, z) = (
            offset(at.x, self.area.min.x)?,
            offset(at.y, self.area.min.y)?,
            offset(at.z, self.area.min.z)?,
        );
        y.checked_mul(self.depth)?
            .checked_add(z)?
            .checked_mul(self.width)?
            .checked_add(x)
    }
}

impl Volume for Snapshot {
    fn bounds(&self) -> BoundingBox {
        let edge = |section: i32, last: bool| {
            let first = section.saturating_mul(SectionPos::SIZE as i32);
            if last {
                first.saturating_add(SectionPos::MASK as i32)
            } else {
                first
            }
        };
        let (min, max) = (self.area.min, self.area.max);
        BoundingBox {
            min: BlockPos::new(edge(min.x, false), edge(min.y, false), edge(min.z, false)),
            max: BlockPos::new(edge(max.x, true), edge(max.y, true), edge(max.z, true)),
        }
    }

    fn access(&self, section: SectionPos) -> Access {
        match self.shared(section) {
            Ok(_) => Access::Read,
            Err(Unavailable::Outside) => Access::Outside,
            Err(Unavailable::Unloaded) => Access::Unloaded,
            Err(Unavailable::Foreign) => Access::Foreign,
        }
    }

    fn column_layout(&self) -> Option<ColumnLayout> {
        self.layout
    }
}

impl BlockVolume for Snapshot {
    type Section<'a> = PalettedSection<'a>;

    fn section(&self, at: SectionPos) -> Result<PalettedSection<'_>, Unavailable> {
        self.shared(at).map(|section| PalettedSection(&section.0))
    }
}

impl SectionVolume for Snapshot {}
