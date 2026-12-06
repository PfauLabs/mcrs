use mcrs_engine_cell::CellIndex;
use mcrs_voxel::ColumnPos;
use rustc_hash::FxHashSet;

use mcrs_minecraft_region_disk::stored_column::StoredColumn;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnAsk {
    pub(crate) from: CellIndex,
    pub column: ColumnPos,
}

#[derive(Clone, Debug)]
pub struct ColumnAnswer {
    pub to: CellIndex,
    pub column: ColumnPos,
    pub(crate) reply: OwnerReply,
}

#[derive(Clone, Debug)]
pub(crate) enum OwnerReply {
    Snapshot(Box<StoredColumn>),
    NotHeld,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnHold {
    pub(crate) column: ColumnPos,
    pub(crate) hold: Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    Hot,
    Cold,
    Written,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColumnOrigin {
    Owner,
    DataLayer,
    Generation,
}

#[derive(Debug, Default)]
pub(crate) struct OtherColumns {
    hot: FxHashSet<ColumnPos>,
    written: FxHashSet<ColumnPos>,
}

impl OtherColumns {
    pub(crate) fn note(&mut self, hold: ColumnHold) {
        match hold.hold {
            Hold::Hot => {
                self.hot.insert(hold.column);
            }
            Hold::Cold => {
                self.hot.remove(&hold.column);
            }
            Hold::Written => {
                self.written.insert(hold.column);
            }
        }
    }

    pub(crate) fn origin(&self, column: ColumnPos) -> ColumnOrigin {
        if self.hot.contains(&column) {
            ColumnOrigin::Owner
        } else if self.written.contains(&column) {
            ColumnOrigin::DataLayer
        } else {
            ColumnOrigin::Generation
        }
    }
}
