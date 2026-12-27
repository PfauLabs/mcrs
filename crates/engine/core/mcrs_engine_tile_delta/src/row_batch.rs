use std::ops::Range;

use bytes::{Bytes, BytesMut};

use crate::entity_id::ViewerId;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowTable {
    records: BytesMut,
    bounds: Vec<u32>,
}

impl RowTable {
    pub(crate) fn with_capacity(rows: usize, bytes: usize) -> Self {
        Self {
            records: BytesMut::with_capacity(bytes),
            bounds: Vec::with_capacity(rows.saturating_add(1)),
        }
    }

    pub fn push(&mut self, write: impl FnOnce(&mut BytesMut)) -> Option<u32> {
        if self.bounds.is_empty() {
            self.bounds.push(0);
        }
        let start = self.records.len();
        write(&mut self.records);
        let end = u32::try_from(self.records.len()).ok();
        let row = u32::try_from(self.rows().len()).ok();
        let Some((end, row)) = end.zip(row) else {
            self.records.truncate(start);
            return None;
        };
        self.bounds.push(end);
        Some(row)
    }

    #[must_use]
    pub fn records(&self) -> &[u8] {
        &self.records
    }

    #[inline]
    #[must_use]
    pub fn range(&self, row: u32) -> Option<Range<usize>> {
        let mut bounds = self.bounds.get(row as usize..)?.iter();
        let start = *bounds.next()?;
        let end = *bounds.next()?;
        Some(start as usize..end as usize)
    }

    #[must_use]
    pub fn row(&self, row: u32) -> &[u8] {
        self.range(row)
            .and_then(|range| self.records.get(range))
            .unwrap_or_default()
    }

    pub fn rows(&self) -> impl ExactSizeIterator<Item = &[u8]> {
        self.bounds.windows(2).map(|bounds| {
            match *bounds {
                [start, end] => self.records.get(start as usize..end as usize),
                _ => None,
            }
            .unwrap_or_default()
        })
    }

    pub fn clear(&mut self) {
        self.records.clear();
        self.bounds.clear();
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowBatch {
    pub table: RowTable,
    pub picks: Vec<u32>,
}

impl RowBatch {
    #[must_use]
    pub fn picks(&self, picks: &Range<u32>) -> &[u32] {
        self.picks
            .get(picks.start as usize..picks.end as usize)
            .unwrap_or_default()
    }

    #[must_use]
    pub fn picked_bytes(&self, picks: &Range<u32>) -> usize {
        let rows = self.picks(picks).iter();
        rows.filter_map(|&row| self.table.range(row))
            .map(|row| row.len())
            .sum()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewerPart {
    Picks(Range<u32>),
    Chunks(Vec<Bytes>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewerOutput {
    pub viewer: ViewerId,
    pub part: ViewerPart,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorldOutput {
    pub batch: RowBatch,
    pub viewers: Vec<ViewerOutput>,
}
