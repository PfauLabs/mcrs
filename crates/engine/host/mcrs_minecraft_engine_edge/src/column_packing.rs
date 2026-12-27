use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::FrameError;
use mcrs_minecraft_protocol::{CompressionThreshold, PackedPacket, PacketEncoder};

pub(crate) struct PackJob {
    pub(crate) packets: Vec<Bytes>,
    pub(crate) threshold: CompressionThreshold,
}

impl PackJob {
    pub(crate) fn run(self) -> Vec<Result<PackedPacket, FrameError>> {
        let Self { packets, threshold } = self;
        let mut encoder = PacketEncoder::default();
        packets
            .iter()
            .map(|packet| PackedPacket::pack(packet, threshold, &mut encoder))
            .collect()
    }
}
