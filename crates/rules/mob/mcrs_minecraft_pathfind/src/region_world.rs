use crate::SearchRegion;
use mcrs_minecraft_collision_world::{
    CollisionSection, CollisionWorld, SectionLookup, SectionMasks, WorldBorder,
};
use mcrs_voxel::{BlockStateId, LocalPos, SectionPos};

pub(crate) struct RegionWorld<'a, 'w, W: CollisionWorld + 'w> {
    pub(crate) world: &'w W,
    pub(crate) region: &'a SearchRegion,
    pub(crate) sections: &'a SectionCache<W::Section<'w>>,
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
        let value = match self.sections.get(at) {
            Some(SectionLookup::Loaded(section)) => SectionValue::Borrowed(section),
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
}

const SLOTS: usize = 64;

pub struct SectionCache<S> {
    sections: [Option<(SectionPos, SectionLookup<S>)>; SLOTS],
    next: usize,
    last: usize,
}

impl<S> Default for SectionCache<S> {
    fn default() -> Self {
        Self {
            sections: core::array::from_fn(|_| None),
            next: 0,
            last: 0,
        }
    }
}

impl<S> SectionCache<S> {
    pub(crate) fn load<'w, W>(&mut self, world: &'w W, at: SectionPos) -> &SectionLookup<S>
    where
        W: CollisionWorld<Section<'w> = S>,
    {
        let holds =
            |entry: &Option<(SectionPos, _)>| entry.as_ref().is_some_and(|(pos, _)| *pos == at);
        if !self.sections.get(self.last).is_some_and(holds) {
            self.last = if let Some(slot) = self.sections.iter().position(holds) {
                slot
            } else {
                let slot = self.next;
                self.next = (slot + 1) % SLOTS;
                if let Some(entry) = self.sections.get_mut(slot) {
                    *entry = Some((at, world.section(at)));
                }
                slot
            };
        }
        match self.sections.get(self.last) {
            Some(Some((_, section))) => section,
            _ => &SectionLookup::Unloaded,
        }
    }

    pub(crate) fn get(&self, at: SectionPos) -> Option<&SectionLookup<S>> {
        self.sections
            .iter()
            .flatten()
            .find(|(pos, _)| *pos == at)
            .map(|(_, section)| section)
    }
}
