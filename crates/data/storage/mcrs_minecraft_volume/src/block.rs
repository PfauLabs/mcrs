use core::num::NonZeroU16;
use mcrs_minecraft_chunk::PaletteEntry;
use mcrs_minecraft_numeric::{OnEqual, SortKey, SortedVec};
use mcrs_voxel::BlockStateId;
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

use crate::access::{Denied, Unavailable, Volume};

pub trait BlockVolume: Volume {
    type Section<'a>: SectionBlocks
    where
        Self: 'a;

    fn section(&self, at: SectionPos) -> Result<Self::Section<'_>, Unavailable>;

    #[inline]
    fn block(&self, at: BlockPos) -> Result<BlockStateId, Unavailable> {
        if !self.contains(at) {
            return Err(Unavailable::Outside);
        }
        self.section(SectionPos::from(at))
            .map(|section| section.get(LocalPos::from(at)))
    }
}

pub trait BlockVolumeMut: BlockVolume {
    type SectionMut<'a>: SectionBlocksMut
    where
        Self: 'a;

    fn section_mut(&mut self, at: SectionPos) -> Result<Self::SectionMut<'_>, Denied>;

    #[inline]
    fn set_block(&mut self, at: BlockPos, state: BlockStateId) -> Result<BlockStateId, Denied> {
        if !self.contains(at) {
            return Err(Denied::Outside);
        }
        self.section_mut(SectionPos::from(at))
            .map(|mut section| section.set(LocalPos::from(at), state))
    }
}

pub trait SectionBlocks {
    fn get(&self, at: LocalPos) -> BlockStateId;

    fn uniform(&self) -> Option<BlockStateId> {
        let first = self.get(LocalPos::from_index(0));
        LocalPos::all()
            .all(|at| self.get(at) == first)
            .then_some(first)
    }

    fn palette<'s>(&'s self, buffer: &'s mut PaletteBuffer) -> Palette<'s> {
        buffer.collect(self)
    }

    fn for_each<F>(&self, mut f: F)
    where
        F: FnMut(LocalPos, BlockStateId),
    {
        for at in LocalPos::all() {
            f(at, self.get(at));
        }
    }

    fn copy_to(&self, out: &mut [BlockStateId; LocalPos::COUNT]) {
        self.for_each(|at, state| {
            if let Some(cell) = out.get_mut(at.index()) {
                *cell = state;
            }
        });
    }
}

pub trait SectionBlocksMut: SectionBlocks {
    fn set(&mut self, at: LocalPos, state: BlockStateId) -> BlockStateId;

    fn fill(&mut self, state: BlockStateId) {
        for at in LocalPos::all() {
            self.set(at, state);
        }
    }

    fn fill_box(&mut self, min: LocalPos, max: LocalPos, state: BlockStateId) {
        for y in min.y()..=max.y() {
            for z in min.z()..=max.z() {
                for x in min.x()..=max.x() {
                    self.set(LocalPos::new(x, y, z), state);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette<'a>(Entries<'a>);

#[derive(Clone, Copy, Debug)]
enum Entries<'a> {
    Uniform(BlockStateId),
    Listed(&'a [PaletteEntry<BlockStateId>]),
}

impl<'a> Palette<'a> {
    pub const fn uniform(state: BlockStateId) -> Self {
        Self(Entries::Uniform(state))
    }

    pub const fn listed(entries: &'a [PaletteEntry<BlockStateId>]) -> Self {
        Self(Entries::Listed(entries))
    }

    pub fn len(&self) -> usize {
        match self.0 {
            Entries::Uniform(_) => 1,
            Entries::Listed(entries) => entries.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (BlockStateId, u16)> + 'a {
        let (uniform, entries) = match self.0 {
            Entries::Uniform(state) => (Some(state), [].as_slice()),
            Entries::Listed(entries) => (None, entries),
        };
        uniform
            .map(|state| (state, LocalPos::COUNT as u16))
            .into_iter()
            .chain(entries.iter().map(|entry| (entry.value, entry.count.get())))
    }

    pub fn any<F>(&self, mut f: F) -> bool
    where
        F: FnMut(BlockStateId) -> bool,
    {
        self.iter().any(|(state, _)| f(state))
    }

    pub fn count<F>(&self, mut f: F) -> u16
    where
        F: FnMut(BlockStateId) -> bool,
    {
        self.iter()
            .filter(|(state, _)| f(*state))
            .fold(0u16, |sum, (_, count)| sum.saturating_add(count))
    }
}

#[derive(Clone, Debug, Default)]
pub struct PaletteBuffer {
    entries: SortedVec<PaletteEntry<BlockStateId>, ByState>,
}

struct ByState;

impl SortKey<'_, PaletteEntry<BlockStateId>> for ByState {
    type Key = BlockStateId;

    fn key(entry: &PaletteEntry<BlockStateId>) -> BlockStateId {
        entry.value
    }
}

impl PaletteBuffer {
    pub fn collect<S: SectionBlocks + ?Sized>(&mut self, section: &S) -> Palette<'_> {
        self.entries.clear();
        let mut run: Option<PaletteEntry<BlockStateId>> = None;
        section.for_each(|_, state| match &mut run {
            Some(entry) if entry.value == state => entry.count = entry.count.saturating_add(1),
            _ => {
                let started = PaletteEntry {
                    value: state,
                    count: NonZeroU16::MIN,
                };
                if let Some(ended) = run.replace(started) {
                    add_run(&mut self.entries, ended);
                }
            }
        });
        if let Some(ended) = run {
            add_run(&mut self.entries, ended);
        }
        Palette(Entries::Listed(&self.entries))
    }
}

fn add_run(
    entries: &mut SortedVec<PaletteEntry<BlockStateId>, ByState>,
    run: PaletteEntry<BlockStateId>,
) {
    let count = entries
        .binary_search_by_key(&run.value, |entry| entry.value)
        .ok()
        .and_then(|slot| entries.get(slot))
        .map_or(run.count, |present| {
            present.count.saturating_add(run.count.get())
        });
    entries.insert(PaletteEntry { count, ..run }, OnEqual::Replace);
}
