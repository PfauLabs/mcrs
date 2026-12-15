use alloc::vec::Vec;

use glam::DVec3;

use crate::PlayerRow;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerTable {
    rows: Vec<PlayerRow>,
}

const COLUMN: f64 = 16.0;
const NEAR_MARGIN: f64 = 1.0;

impl PlayerTable {
    #[must_use]
    pub fn new(rows: impl IntoIterator<Item = PlayerRow>) -> Self {
        let mut table = Self::default();
        table.rebuild(rows);
        table
    }

    pub fn rebuild(&mut self, rows: impl IntoIterator<Item = PlayerRow>) {
        self.rows.clear();
        self.rows.extend(rows);
        self.rows
            .sort_unstable_by_key(|row| (column_of(row), row.key, row.player));
    }

    #[must_use]
    pub fn qualified_within(&self, position: DVec3, reach: f64) -> bool {
        self.rows.iter().any(|player| {
            player.is_qualified() && player.position.distance_squared(position) < reach * reach
        })
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn collect_near(&self, position: DVec3, range: f64, out: &mut Vec<PlayerRow>) {
        let reach = range + NEAR_MARGIN;
        let margin = DVec3::new(reach, 0.0, reach);
        self.collect_in(position - margin, position + margin, out);
    }

    pub fn collect_in(&self, min: DVec3, max: DVec3, out: &mut Vec<PlayerRow>) {
        let start = out.len();
        let (min_x, min_z) = column(min.x, min.z);
        let (max_x, max_z) = column(max.x, max.z);
        for x in min_x..=max_x {
            let first = self.rows.partition_point(|row| column_of(row) < (x, min_z));
            out.extend(
                self.rows
                    .iter()
                    .skip(first)
                    .take_while(|row| column_of(row) <= (x, max_z))
                    .filter(|row| {
                        (min.x..=max.x).contains(&row.position.x)
                            && (min.z..=max.z).contains(&row.position.z)
                    })
                    .copied(),
            );
        }
        if let Some(found) = out.get_mut(start..) {
            found.sort_unstable_by_key(|row| (row.key, row.player));
        }
    }
}

fn column_of(row: &PlayerRow) -> (i32, i32) {
    column(row.position.x, row.position.z)
}

fn column(x: f64, z: f64) -> (i32, i32) {
    (
        libm::floor(x / COLUMN) as i32,
        libm::floor(z / COLUMN) as i32,
    )
}
