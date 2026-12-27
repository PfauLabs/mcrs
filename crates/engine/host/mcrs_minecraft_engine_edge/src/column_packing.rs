use std::time::Instant;

use mcrs_engine_link::Placement;
use mcrs_minecraft_network::PoolWork;
use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::FrameError;
use mcrs_minecraft_protocol::{CompressionThreshold, PackedPacket, PacketEncoder};

use crate::edge_stats::ColumnPack;

const MAX_COLUMNS_PER_JOB: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Packing {
    #[default]
    AtOnce,
    InTasks,
}

impl From<Placement> for Packing {
    fn from(placement: Placement) -> Self {
        match placement {
            Placement::Inline => Self::AtOnce,
            _ => Self::InTasks,
        }
    }
}

pub(crate) fn columns_per_job(columns: usize, threads: usize) -> usize {
    columns
        .saturating_sub(1)
        .checked_div(threads)
        .map_or(MAX_COLUMNS_PER_JOB, |full| {
            full.saturating_add(1).min(MAX_COLUMNS_PER_JOB)
        })
}

pub(crate) type MeasuredPack = (Vec<Result<PackedPacket, FrameError>>, ColumnPack);

pub(crate) struct PackJob {
    packets: Vec<Bytes>,
    threshold: CompressionThreshold,
    started: Instant,
}

impl PackJob {
    pub(crate) fn new(packets: Vec<Bytes>, threshold: CompressionThreshold) -> Self {
        Self {
            packets,
            threshold,
            started: Instant::now(),
        }
    }

    pub(crate) fn run(self) -> MeasuredPack {
        let Self {
            packets,
            threshold,
            started,
        } = self;
        let wait = started.elapsed();
        let running = Instant::now();
        let mut encoder = PacketEncoder::default();
        let packets: Vec<_> = packets
            .into_iter()
            .map(|packet| PackedPacket::pack(&packet, threshold, &mut encoder))
            .collect();
        let pack = ColumnPack(PoolWork {
            count: packets.len(),
            run: running.elapsed(),
            wait,
        });
        (packets, pack)
    }
}
