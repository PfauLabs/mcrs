use bytes::Bytes;

use crate::crowd_table::CrowdTable;
use crate::entity_id::ViewerId;
use crate::tile_delta::TileDelta;
use crate::viewer_bytes::ViewerBytes;
use mcrs_minecraft_entity_key::EntityId;

pub trait ReplicationCodec {
    type Data;
    type Input;

    fn apply(&mut self, tick: u64, delta: &TileDelta<Self::Data>);

    fn start_entity(&mut self, subject: EntityId);

    fn write_news(&mut self, tick: u64, table: &mut CrowdTable);

    fn write_removal(&mut self, subject: EntityId, table: &mut CrowdTable);

    fn write_spawn(&mut self, subject: EntityId, table: &mut CrowdTable);

    fn hold(&mut self, viewer: ViewerId, change: Hold<'_>, chunks: &mut Vec<Bytes>);

    fn finish_tick(&mut self, tick: u64, out: &mut Vec<ViewerBytes>);

    fn receive(&mut self, input: Self::Input);

    fn tracking_range(&self, subject: EntityId) -> Option<u32>;

    fn position(&self, subject: EntityId) -> Option<[f64; 3]>;

    fn is_behind(&self, viewer: ViewerId) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold<'a> {
    Gain { subject: EntityId },
    Lose { subjects: &'a [EntityId] },
    Forget,
}
