use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_entity_key::TileKey;

use crate::bucket_sort::bucket_sort;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TileRows {
    rows: Vec<GridRow>,
    tiles: Vec<usize>,
    missed: Vec<GridRow>,
    sorted: Vec<GridRow>,
    starts: Vec<usize>,
}

impl TileRows {
    pub(crate) fn push(&mut self, row: GridRow, tile: Option<usize>) {
        match tile {
            Some(tile) => {
                self.tiles.push(tile);
                self.rows.push(row);
            }
            None => self.missed.push(row),
        }
    }

    pub(crate) fn resolve_missed(&mut self, mut tile_of: impl FnMut(TileKey) -> usize) {
        for row in self.missed.drain(..) {
            self.tiles.push(tile_of(TileKey::at(row.position)));
            self.rows.push(row);
        }
    }

    pub fn sort(&mut self) {
        let Self {
            rows,
            tiles,
            sorted,
            starts,
            ..
        } = self;
        let count = tiles.iter().max().map_or(0, |last| last.saturating_add(1));
        bucket_sort(rows, tiles.iter().copied(), count, sorted, starts);
    }

    pub(crate) fn rows_of(&self, tile: usize) -> &[GridRow] {
        let start = self.starts.get(tile);
        let end = tile.checked_add(1).and_then(|next| self.starts.get(next));
        match (start, end) {
            (Some(&start), Some(&end)) => self.sorted.get(start..end).unwrap_or_default(),
            _ => &[],
        }
    }

    pub(crate) fn clear(&mut self) {
        self.rows.clear();
        self.tiles.clear();
        self.missed.clear();
        self.sorted.clear();
        self.starts.clear();
    }
}
