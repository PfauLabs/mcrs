use std::collections::BTreeMap;
use std::ops::ControlFlow;

use mcrs_minecraft_chunk::PalettedContainer;
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, SectionPos};

use mcrs_minecraft_volume::{
    Access, BlockVolume, BlockVolumeMut, Denied, Missing, SectionBox, SectionVolume, Unavailable,
    VisitOptions, VisitOrder, Volume,
};

use crate::paletted::{Container, PalettedSection, PalettedSectionMut};

type Key = (i32, i32, i32);

const fn key(at: SectionPos) -> Key {
    (at.0.y, at.0.z, at.0.x)
}

fn position((y, z, x): Key) -> SectionPos {
    SectionPos::new(x, y, z)
}

#[derive(Clone, Debug)]
pub struct SparseVolume {
    bounds: BoundingBox,
    sections: BTreeMap<Key, Container>,
}

impl SparseVolume {
    pub fn new(bounds: BoundingBox) -> Self {
        Self {
            bounds,
            sections: BTreeMap::new(),
        }
    }

    pub fn unbounded() -> Self {
        Self::new(BoundingBox {
            min: BlockPos::new(i32::MIN, i32::MIN, i32::MIN),
            max: BlockPos::new(i32::MAX, i32::MAX, i32::MAX),
        })
    }

    pub fn insert(&mut self, at: SectionPos, state: BlockStateId) -> bool {
        if !at.is_inside(self.bounds) {
            return false;
        }
        self.sections
            .insert(key(at), PalettedContainer::Homogeneous(state));
        true
    }

    pub fn remove(&mut self, at: SectionPos) -> bool {
        self.sections.remove(&key(at)).is_some()
    }

    pub fn len(&self) -> usize {
        self.sections.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }
}

impl Volume for SparseVolume {
    fn bounds(&self) -> BoundingBox {
        self.bounds
    }

    fn access(&self, section: SectionPos) -> Access {
        if !section.intersects(self.bounds) {
            Access::Outside
        } else if self.sections.contains_key(&key(section)) {
            Access::Write
        } else {
            Access::Unloaded
        }
    }
}

impl BlockVolume for SparseVolume {
    type Section<'a> = PalettedSection<'a>;

    fn section(&self, at: SectionPos) -> Result<PalettedSection<'_>, Unavailable> {
        match self.sections.get(&key(at)) {
            Some(section) => Ok(PalettedSection(section)),
            None if at.intersects(self.bounds) => Err(Unavailable::Unloaded),
            None => Err(Unavailable::Outside),
        }
    }
}

impl BlockVolumeMut for SparseVolume {
    type SectionMut<'a> = PalettedSectionMut<'a>;

    fn section_mut(&mut self, at: SectionPos) -> Result<PalettedSectionMut<'_>, Denied> {
        let why = if at.intersects(self.bounds) {
            Denied::Unloaded
        } else {
            Denied::Outside
        };
        self.sections
            .get_mut(&key(at))
            .map(PalettedSectionMut)
            .ok_or(why)
    }
}

impl SectionVolume for SparseVolume {
    fn visit_sections<B, F>(
        &self,
        area: SectionBox,
        options: VisitOptions,
        mut f: F,
    ) -> ControlFlow<B>
    where
        F: FnMut(SectionPos, Result<PalettedSection<'_>, Unavailable>) -> ControlFlow<B>,
    {
        if options.missing == Missing::Report || options.order == VisitOrder::ColumnMajor {
            return area.visit(self, options, f);
        }
        if area.is_empty() {
            return ControlFlow::Continue(());
        }
        self.sections
            .range(key(area.min)..=key(area.max))
            .map(|(held, section)| (position(*held), section))
            .filter(|(at, _)| area.contains(*at))
            .try_for_each(|(at, section)| f(at, Ok(PalettedSection(section))))
    }
}
