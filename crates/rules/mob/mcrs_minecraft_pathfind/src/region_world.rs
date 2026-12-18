use crate::{SearchRegion, SearchScratch};
use mcrs_minecraft_collision_world::{
    CollisionSection, CollisionWorld, FluidSample, SectionLookup, SectionMasks, WorldBorder,
};
use mcrs_voxel::{BlockPos, BlockStateId, LocalPos, SectionPos};

pub(crate) struct RegionWorld<'a, 'w, W: CollisionWorld + 'w> {
    pub(crate) world: &'w W,
    pub(crate) region: &'a SearchRegion,
    pub(crate) scratch: &'a SearchScratch<W::Section<'w>>,
}
enum SectionValue<'a, S> {
    Borrowed(&'a S),
    Owned(S),
}
pub(crate) struct RegionSection<'a, S> {
    value: SectionValue<'a, S>,
    at: SectionPos,
    region: &'a SearchRegion,
}
impl<S: CollisionSection> CollisionSection for RegionSection<'_, S> {
    fn masks(&self) -> Option<&SectionMasks> {
        match &self.value {
            SectionValue::Borrowed(section) => section.masks(),
            SectionValue::Owned(section) => section.masks(),
        }
    }
    fn state(&self, at: LocalPos) -> BlockStateId {
        let position =
            self.at
                .min_block()
                .offset(i32::from(at.x()), i32::from(at.y()), i32::from(at.z()));
        if !self.region.contains(position) {
            return BlockStateId::AIR;
        }
        match &self.value {
            SectionValue::Borrowed(section) => section.state(at),
            SectionValue::Owned(section) => section.state(at),
        }
    }
}
impl<'w, W: CollisionWorld> CollisionWorld for RegionWorld<'_, 'w, W> {
    type Section<'a>
        = RegionSection<'a, W::Section<'w>>
    where
        Self: 'a;
    fn section(&self, at: SectionPos) -> SectionLookup<Self::Section<'_>> {
        if !self.region.contains_section(at) {
            return SectionLookup::Unloaded;
        }
        let cached = self
            .scratch
            .paths
            .sections
            .iter()
            .flatten()
            .find(|(pos, _)| *pos == at);
        let value = match cached {
            Some((_, SectionLookup::Loaded(section))) => SectionValue::Borrowed(section),
            Some(_) => return SectionLookup::Unloaded,
            None => match self.world.section(at) {
                SectionLookup::Loaded(section) => SectionValue::Owned(section),
                _ => return SectionLookup::Unloaded,
            },
        };
        SectionLookup::Loaded(RegionSection {
            value,
            at,
            region: self.region,
        })
    }
    fn border(&self) -> Option<&WorldBorder> {
        self.world.border()
    }
    fn fluid_at(&self, pos: BlockPos) -> Option<FluidSample> {
        if !self.region.contains(pos) {
            return None;
        }
        self.world.fluid_at(pos)
    }
}
