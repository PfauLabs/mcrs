use mcrs_minecraft_network::{Instant, PoolWork, PoolWorkKind};
use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::FrameError;
use mcrs_minecraft_protocol::{CompressionThreshold, PackedPacket, PacketEncoder};

const MIN_COLUMNS_PER_JOB: usize = 4;

const MAX_COLUMNS_PER_JOB: usize = 16;

pub(crate) fn job_count(columns: usize, threads: usize) -> usize {
    (columns / MIN_COLUMNS_PER_JOB)
        .min(threads)
        .max((columns / MAX_COLUMNS_PER_JOB).saturating_add(1))
}

pub struct MeasuredPack {
    pub(crate) packets: Vec<Result<PackedPacket, FrameError>>,
    pub(crate) work: PoolWork,
}

pub(crate) struct PackJob {
    packets: Vec<Bytes>,
    threshold: CompressionThreshold,
    planned: Instant,
}

impl PackJob {
    pub(crate) fn new(packets: Vec<Bytes>, threshold: CompressionThreshold) -> Self {
        Self {
            packets,
            threshold,
            planned: Instant::now(),
        }
    }

    pub(crate) fn run(self) -> MeasuredPack {
        let Self {
            packets,
            threshold,
            planned,
        } = self;
        let mut encoder = PacketEncoder::default();
        let mut packed = Vec::with_capacity(packets.len());
        let work = PoolWork::measure(PoolWorkKind::Columns, planned, || {
            for packet in packets {
                packed.push(PackedPacket::pack(&packet, threshold, &mut encoder));
            }
            packed.len()
        });
        MeasuredPack {
            packets: packed,
            work,
        }
    }
}
