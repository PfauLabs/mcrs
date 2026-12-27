use std::time::Instant;

use mcrs_minecraft_network::PoolWork;
use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::FrameError;
use mcrs_minecraft_protocol::{CompressionThreshold, PackedPacket, PacketEncoder};

use crate::edge_stats::ColumnPack;

const MIN_COLUMNS_PER_JOB: usize = 4;

const MAX_COLUMNS_PER_JOB: usize = 16;

pub(crate) fn job_count(columns: usize, threads: usize) -> usize {
    (columns / MIN_COLUMNS_PER_JOB)
        .min(threads)
        .max((columns / MAX_COLUMNS_PER_JOB).saturating_add(1))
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
