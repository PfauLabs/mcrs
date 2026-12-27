use bytes::Bytes;
use flate2::Decompress;

use crate::frame::{FrameError, inflate};
use crate::{CompressionThreshold, Decode, PacketEncoder, VarInt};

const PACKED: CompressionThreshold = CompressionThreshold(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedPacket {
    frame: Bytes,
    unpacked_len: usize,
    head: [u8; VarInt::MAX_SIZE],
}

impl PackedPacket {
    pub fn pack(packet: &[u8], encoder: &mut PacketEncoder) -> Result<Self, FrameError> {
        encoder.clear();
        encoder.append_encoded(packet, PACKED)?;
        let frame = Bytes::copy_from_slice(encoder.framed());
        encoder.clear();
        let mut head = [0; VarInt::MAX_SIZE];
        for (head, &byte) in head.iter_mut().zip(packet) {
            *head = byte;
        }
        Ok(Self {
            frame,
            unpacked_len: packet.len(),
            head,
        })
    }

    #[must_use]
    pub fn head(&self) -> [u8; VarInt::MAX_SIZE] {
        self.head
    }

    #[must_use]
    pub fn frame(&self) -> &Bytes {
        &self.frame
    }

    #[must_use]
    pub fn unpacked_len(&self) -> usize {
        self.unpacked_len
    }
}

#[derive(Default)]
pub struct PacketUnpacker {
    inflater: Option<Decompress>,
    packet: Vec<u8>,
}

impl PacketUnpacker {
    pub fn unpack(&mut self, frame: &[u8]) -> Result<&[u8], FrameError> {
        let mut stream = frame;
        VarInt::decode(&mut stream).map_err(|_| FrameError::MalformedLength)?;
        let len = VarInt::decode(&mut stream).map_err(|_| FrameError::MalformedDataLength)?;
        let len = usize::try_from(len.0).map_err(|_| FrameError::MalformedDataLength)?;
        let inflater = self.inflater.get_or_insert_with(|| Decompress::new(true));
        self.packet.clear();
        inflate(stream, len, inflater, &mut self.packet)?;
        Ok(&self.packet)
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.packet.capacity()
    }
}
