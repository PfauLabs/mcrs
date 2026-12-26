use bevy_ecs::prelude::Component;
use mcrs_minecraft_core::MaxViewDistance;
use mcrs_voxel::ColumnPos;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerViewDistance {
    distance: u8,
}

impl PlayerViewDistance {
    #[must_use]
    pub fn new(requested: u8, limit: MaxViewDistance) -> Self {
        Self {
            distance: requested
                .min(limit.columns())
                .max(MaxViewDistance::MIN.columns()),
        }
    }

    #[must_use]
    pub const fn distance(self) -> u8 {
        self.distance
    }
}

pub const VIEW_MARGIN: u8 = 1;

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[component(storage = "SparseSet")]
pub struct SentChunkView(pub Option<ChunkTrackingView>);

#[derive(Debug, PartialEq, Eq, Hash, Copy, Clone)]
pub struct ChunkTrackingView {
    pub center: ColumnPos,
    pub distance: u8,
    pub section_rows: u32,
}

impl Default for ChunkTrackingView {
    fn default() -> Self {
        Self {
            center: ColumnPos::new(0, 0),
            distance: 12,
            section_rows: u32::MAX,
        }
    }
}

impl ChunkTrackingView {
    pub fn new(center: ColumnPos, distance: u8, section_rows: u32) -> Self {
        Self {
            center,
            distance,
            section_rows,
        }
    }

    fn min_x(&self) -> i32 {
        self.center.x - (i32::from(self.distance) + 1)
    }
    fn min_z(&self) -> i32 {
        self.center.z - (i32::from(self.distance) + 1)
    }
    fn max_x(&self) -> i32 {
        self.center.x + (i32::from(self.distance) + 1)
    }
    fn max_z(&self) -> i32 {
        self.center.z + (i32::from(self.distance) + 1)
    }

    #[must_use]
    pub fn reaches(&self, column: ColumnPos, slack: i32) -> bool {
        let reach = i64::from(self.distance) + i64::from(slack);
        i64::from(column.x.abs_diff(self.center.x)) <= reach
            && i64::from(column.z.abs_diff(self.center.z)) <= reach
    }

    pub fn each_column(&self, mut f: impl FnMut(ColumnPos)) {
        let d = i32::from(self.distance);
        for x in self.center.x.saturating_sub(d)..=self.center.x.saturating_add(d) {
            for z in self.center.z.saturating_sub(d)..=self.center.z.saturating_add(d) {
                f(ColumnPos::new(x, z));
            }
        }
    }

    pub fn diff_columns(
        old: &ChunkTrackingView,
        new: &ChunkTrackingView,
        mut on_load: impl FnMut(ColumnPos),
        mut on_unload: impl FnMut(ColumnPos),
    ) {
        if old.center.x == new.center.x
            && old.center.z == new.center.z
            && old.distance == new.distance
        {
            return;
        }
        let min_x = old.min_x().min(new.min_x());
        let max_x = old.max_x().max(new.max_x());
        let min_z = old.min_z().min(new.min_z());
        let max_z = old.max_z().max(new.max_z());
        for x in min_x..=max_x {
            for z in min_z..=max_z {
                let column = ColumnPos::new(x, z);
                match (old.reaches(column, 0), new.reaches(column, 0)) {
                    (false, true) => on_load(column),
                    (true, false) => on_unload(column),
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod contains_column_tests {
    use super::*;

    #[test]
    fn a_column_outside_the_horizontal_reach_is_gone() {
        let view = ChunkTrackingView::new(ColumnPos::new(0, 0), 12, 1);
        assert!(view.reaches(ColumnPos::new(12, -12), 0));
        assert!(!view.reaches(ColumnPos::new(13, 0), 0));
        assert!(!view.reaches(ColumnPos::new(0, -13), 0));
    }
}
