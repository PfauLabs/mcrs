use std::collections::hash_map::Entry;
use std::ops::RangeInclusive;

use mcrs_voxel::{ColumnPos, SectionPos};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

#[derive(Debug, Default)]
pub(crate) struct SpanCoverage {
    columns: FxHashMap<ColumnPos, SmallVec<[Span; 1]>>,
}

#[derive(Debug)]
struct Span {
    low: i32,
    high: i32,
    holders: u32,
}

impl Span {
    fn is(&self, sections: &RangeInclusive<i32>) -> bool {
        self.low == *sections.start() && self.high == *sections.end()
    }

    fn sections(&self) -> RangeInclusive<i32> {
        self.low..=self.high
    }
}

impl SpanCoverage {
    pub(crate) fn contains(&self, pos: SectionPos) -> bool {
        self.columns
            .get(&ColumnPos::new(pos.x, pos.z))
            .is_some_and(|spans| spans.iter().any(|span| span.sections().contains(&pos.y)))
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    pub(crate) fn raise(
        &mut self,
        column: ColumnPos,
        sections: &RangeInclusive<i32>,
        excluded: Option<&RangeInclusive<i32>>,
        entered: impl FnMut(RangeInclusive<i32>),
    ) {
        let spans = self.columns.entry(column).or_default();
        uncovered(sections, spans, excluded, entered);
        match spans.iter_mut().find(|span| span.is(sections)) {
            Some(span) => span.holders = span.holders.saturating_add(1),
            None => spans.push(Span {
                low: *sections.start(),
                high: *sections.end(),
                holders: 1,
            }),
        }
    }

    #[must_use]
    pub(crate) fn lower(
        &mut self,
        column: ColumnPos,
        sections: &RangeInclusive<i32>,
        kept: Option<&RangeInclusive<i32>>,
        left: impl FnMut(RangeInclusive<i32>),
    ) -> bool {
        let Entry::Occupied(mut entry) = self.columns.entry(column) else {
            return false;
        };
        let spans = entry.get_mut();
        let Some(slot) = spans.iter().position(|span| span.is(sections)) else {
            return false;
        };
        let Some(span) = spans.get_mut(slot) else {
            return false;
        };
        span.holders = span.holders.saturating_sub(1);
        if span.holders > 0 {
            return true;
        }
        spans.swap_remove(slot);
        uncovered(sections, spans, kept, left);
        if spans.is_empty() {
            entry.remove();
        }
        true
    }
}

fn uncovered(
    sections: &RangeInclusive<i32>,
    spans: &[Span],
    also: Option<&RangeInclusive<i32>>,
    mut gap: impl FnMut(RangeInclusive<i32>),
) {
    let covers = || spans.iter().map(Span::sections).chain(also.cloned());
    let mut from = *sections.start();
    while from <= *sections.end() {
        let covered_to = covers()
            .filter(|cover| cover.contains(&from))
            .map(|cover| *cover.end())
            .max();
        let to = covered_to.unwrap_or_else(|| {
            let next = covers()
                .map(|cover| *cover.start())
                .filter(|&start| start > from)
                .min();
            let to = next.map_or(*sections.end(), |start| {
                start.saturating_sub(1).min(*sections.end())
            });
            gap(from..=to);
            to
        });
        let Some(next) = to.checked_add(1) else {
            return;
        };
        from = next;
    }
}
