use crate::random_tick_table::RandomTickTable;
use mcrs_minecraft_numeric::{Itself, OnEqual, SortedVec};
use mcrs_minecraft_volume::{Palette, PaletteBuffer, SectionBlocks, SectionBlocksMut};
use mcrs_voxel::{BlockStateId, LocalPos};
use std::ops::Deref;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TickingPositions {
    positions: SortedVec<u16, Itself>,
}

impl TickingPositions {
    pub fn rebuild<S: SectionBlocks + ?Sized>(
        &mut self,
        section: &S,
        table: &RandomTickTable,
        palette: &mut PaletteBuffer,
    ) {
        self.positions.clear();
        if !section.palette(palette).any(|state| table.ticks(state)) {
            return;
        }
        section.for_each(|at, state| {
            if table.ticks(state) {
                self.positions.insert(local_index(at), OnEqual::Keep);
            }
        });
    }

    pub fn record(
        &mut self,
        at: LocalPos,
        old: BlockStateId,
        new: BlockStateId,
        table: &RandomTickTable,
    ) {
        let index = local_index(at);
        match (table.ticks(old), table.ticks(new)) {
            (false, true) => {
                self.positions.insert(index, OnEqual::Keep);
            }
            (true, false) => {
                self.positions.remove(&index);
            }
            _ => {}
        }
    }
}

impl Deref for TickingPositions {
    type Target = [u16];

    fn deref(&self) -> &[u16] {
        &self.positions
    }
}

fn local_index(at: LocalPos) -> u16 {
    at.index() as u16
}

#[derive(Debug)]
pub struct TickingSectionMut<'a, S> {
    section: S,
    tracker: Option<Tracker<'a>>,
}

#[derive(Debug)]
struct Tracker<'a> {
    ticking: &'a mut TickingPositions,
    table: &'a RandomTickTable,
}

impl<'a, S: SectionBlocksMut> TickingSectionMut<'a, S> {
    pub fn new(section: S, ticking: &'a mut TickingPositions, table: &'a RandomTickTable) -> Self {
        Self {
            section,
            tracker: Some(Tracker { ticking, table }),
        }
    }

    pub fn untracked(section: S) -> Self {
        Self {
            section,
            tracker: None,
        }
    }

    fn rebuild(&mut self) {
        if let Some(tracker) = self.tracker.as_mut() {
            tracker
                .ticking
                .rebuild(&self.section, tracker.table, &mut PaletteBuffer::default());
        }
    }
}

impl<S: SectionBlocksMut> SectionBlocks for TickingSectionMut<'_, S> {
    #[inline]
    fn get(&self, at: LocalPos) -> BlockStateId {
        self.section.get(at)
    }

    fn palette<'s>(&'s self, buffer: &'s mut PaletteBuffer) -> Palette<'s> {
        self.section.palette(buffer)
    }
}

impl<S: SectionBlocksMut> SectionBlocksMut for TickingSectionMut<'_, S> {
    fn set(&mut self, at: LocalPos, state: BlockStateId) -> BlockStateId {
        let old = self.section.set(at, state);
        if let Some(tracker) = self.tracker.as_mut() {
            tracker.ticking.record(at, old, state, tracker.table);
        }
        old
    }

    fn fill(&mut self, state: BlockStateId) {
        self.section.fill(state);
        self.rebuild();
    }

    fn fill_box(&mut self, min: LocalPos, max: LocalPos, state: BlockStateId) {
        self.section.fill_box(min, max, state);
        self.rebuild();
    }
}
