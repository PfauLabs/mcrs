use bytes::Bytes;
use flate2::Decompress;

use crate::frame::{FrameError, inflate};
use crate::{CompressionThreshold, Decode, PacketEncoder, VarInt};

const PACKED: CompressionThreshold = CompressionThreshold(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub enum PackedForm {
    #[default]
    Frame,
    Packet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedPacket {
    bytes: Bytes,
    form: PackedForm,
    unpacked_len: usize,
    head: [u8; VarInt::MAX_SIZE],
}

impl PackedPacket {
    pub fn pack(
        packet: &[u8],
        form: PackedForm,
        encoder: &mut PacketEncoder,
    ) -> Result<Self, FrameError> {
        let bytes = match form {
            PackedForm::Frame => {
                encoder.clear();
                encoder.append_encoded(packet, PACKED)?;
                let frame = Bytes::copy_from_slice(encoder.framed());
                encoder.clear();
                frame
            }
            PackedForm::Packet => Bytes::copy_from_slice(packet),
        };
        let mut head = [0; VarInt::MAX_SIZE];
        for (head, &byte) in head.iter_mut().zip(packet) {
            *head = byte;
        }
        Ok(Self {
            bytes,
            form,
            unpacked_len: packet.len(),
            head,
        })
    }

    #[must_use]
    pub fn head(&self) -> [u8; VarInt::MAX_SIZE] {
        self.head
    }

    #[must_use]
    pub fn bytes(&self) -> &Bytes {
        &self.bytes
    }

    #[must_use]
    pub fn form(&self) -> PackedForm {
        self.form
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
