use alloc::vec::Vec;

use crate::content::MAX_COLUMNS;
use crate::entry::TabEntry;
use crate::row::{Override, Row};

pub(crate) const MAX_HEIGHT: usize = 20;

const SMALLEST_HEIGHT: [usize; MAX_COLUMNS] = [0, 11, 14, 16];

#[derive(Debug, Default)]
struct Column {
    shown: Vec<usize>,
    blanks_start: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Columns {
    columns: [Column; MAX_COLUMNS],
    used: usize,
    height: usize,
}

impl Columns {
    pub(crate) fn clear(&mut self) {
        for column in &mut self.columns {
            column.shown.clear();
        }
        self.used = 0;
        self.height = 0;
    }

    pub(crate) fn push(&mut self, common: impl Iterator<Item = usize>, blanks_start: usize) {
        if let Some(column) = self.columns.get_mut(self.used) {
            column.shown.extend(common.take(MAX_HEIGHT));
            column.blanks_start = blanks_start;
            self.used += 1;
        }
        self.height = height(self.used().map(|column| column.shown.len()));
    }

    fn used(&self) -> impl Iterator<Item = &Column> {
        self.columns.iter().take(self.used)
    }

    pub(crate) fn shown<'a>(&'a self, rows: &'a [Row]) -> impl Iterator<Item = TabEntry> + 'a {
        self.used().flat_map(|column| {
            let blanks =
                column.blanks_start..column.blanks_start + self.height - column.shown.len();
            let shown = column.shown.iter().copied().chain(blanks);
            shown.filter_map(|row| Some(rows.get(row)?.entry))
        })
    }

    pub(crate) fn overlay(&self, own: &[usize], rows: &[Row], overrides: &mut Vec<Override>) {
        let mut own = own.iter().copied().peekable();
        let mut lengths = [0; MAX_COLUMNS];
        let mut change = |row: usize, shown: bool| {
            overrides.extend(rows.get(row).map(|row| Override {
                uuid: row.entry.uuid,
                entry: shown.then_some(row.entry),
            }));
        };
        for (column, length) in self.used().zip(&mut lengths) {
            let mut common = column.shown.iter().copied().peekable();
            loop {
                let is_next = |row: &usize| {
                    *row < column.blanks_start && common.peek().is_none_or(|common| row < common)
                };
                if let Some(row) = own.next_if(is_next) {
                    if *length < MAX_HEIGHT {
                        change(row, true);
                        *length += 1;
                    }
                } else if let Some(row) = common.next() {
                    if *length < MAX_HEIGHT {
                        *length += 1;
                    } else {
                        change(row, false);
                    }
                } else {
                    break;
                }
            }
        }
        let height = height(lengths.iter().copied().take(self.used));
        for (column, length) in self.used().zip(lengths) {
            let common = self.height - column.shown.len();
            let wanted = height - length;
            for blank in common.min(wanted)..common.max(wanted) {
                change(column.blanks_start + blank, wanted > common);
            }
        }
    }
}

fn height(lengths: impl Iterator<Item = usize>) -> usize {
    lengths
        .zip(SMALLEST_HEIGHT)
        .fold(0, |height, (length, smallest)| {
            height.max(length).max(smallest)
        })
}
