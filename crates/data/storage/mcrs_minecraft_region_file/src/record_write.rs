use mcrs_voxel::ColumnPos;

use crate::record_payload::RecordPayload;
use crate::region_error::RegionError;
use crate::unforced::Unforced;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SynchronousWrites {
    #[default]
    On,
    Off,
}

#[derive(Clone, Copy, Debug)]
pub struct RegionRecord<'a> {
    pub pos: ColumnPos,
    pub payload: &'a RecordPayload,
}

#[derive(Debug, Default)]
pub struct WrittenBatch {
    pub unforced: Unforced,
    pub failed_deletes: Vec<RegionError>,
}
