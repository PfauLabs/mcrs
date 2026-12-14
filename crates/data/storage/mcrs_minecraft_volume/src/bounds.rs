use std::ops::ControlFlow;

use mcrs_voxel::{BoundingBox, SectionPos};

use crate::access::Unavailable;
use crate::block::BlockVolume;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum VisitOrder {
    SectionMajor,
    ColumnMajor,
    Any,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SectionBox {
    pub min: SectionPos,
    pub max: SectionPos,
}

impl SectionBox {
    pub fn covering(blocks: BoundingBox) -> Self {
        Self {
            min: SectionPos::from(blocks.min),
            max: SectionPos::from(blocks.max),
        }
    }

    pub fn contains(&self, at: SectionPos) -> bool {
        (self.min.cmple(at.0) & at.cmple(self.max.0)).all()
    }

    pub fn iter(&self, order: VisitOrder) -> impl Iterator<Item = SectionPos> + use<> {
        let (min, max) = (self.min, self.max);
        let column_major = order == VisitOrder::ColumnMajor;
        let (outer, inner) = if column_major {
            (min.x..=max.x, min.y..=max.y)
        } else {
            (min.y..=max.y, min.x..=max.x)
        };
        outer.flat_map(move |a| {
            let inner = inner.clone();
            (min.z..=max.z).flat_map(move |z| {
                inner.clone().map(move |b| {
                    if column_major {
                        SectionPos::new(a, b, z)
                    } else {
                        SectionPos::new(b, a, z)
                    }
                })
            })
        })
    }

    pub fn len(&self) -> u64 {
        span(self.min.x, self.max.x)
            .saturating_mul(span(self.min.y, self.max.y))
            .saturating_mul(span(self.min.z, self.max.z))
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub(crate) fn span(lo: i32, hi: i32) -> u64 {
    u64::try_from(i64::from(hi).wrapping_sub(i64::from(lo)).wrapping_add(1)).unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Missing {
    Skip,
    Report,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct VisitOptions {
    pub order: VisitOrder,
    pub missing: Missing,
}

pub trait SectionVolume: BlockVolume {
    fn visit_sections<B, F>(&self, area: SectionBox, options: VisitOptions, f: F) -> ControlFlow<B>
    where
        F: FnMut(SectionPos, Result<Self::Section<'_>, Unavailable>) -> ControlFlow<B>,
    {
        area.visit(self, options, f)
    }
}

impl SectionBox {
    pub fn visit<V, B, F>(&self, volume: &V, options: VisitOptions, mut f: F) -> ControlFlow<B>
    where
        V: BlockVolume + ?Sized,
        F: FnMut(SectionPos, Result<V::Section<'_>, Unavailable>) -> ControlFlow<B>,
    {
        let mut visit = |at: SectionPos| match volume.section(at) {
            Err(_) if options.missing == Missing::Skip => ControlFlow::Continue(()),
            section => f(at, section),
        };
        self.iter(options.order).try_for_each(&mut visit)
    }
}
