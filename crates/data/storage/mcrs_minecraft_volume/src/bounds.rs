use mcrs_voxel::SectionPos;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SectionBox {
    pub min: SectionPos,
    pub max: SectionPos,
}

impl SectionBox {
    pub fn contains(&self, at: SectionPos) -> bool {
        (self.min.cmple(at.0) & at.cmple(self.max.0)).all()
    }

    pub fn iter(&self) -> impl Iterator<Item = SectionPos> + use<> {
        let (min, max) = (self.min, self.max);
        (min.y..=max.y).flat_map(move |y| {
            (min.z..=max.z)
                .flat_map(move |z| (min.x..=max.x).map(move |x| SectionPos::new(x, y, z)))
        })
    }
}

pub(crate) fn span(lo: i32, hi: i32) -> u64 {
    u64::try_from(i64::from(hi).wrapping_sub(i64::from(lo)).wrapping_add(1)).unwrap_or(0)
}
