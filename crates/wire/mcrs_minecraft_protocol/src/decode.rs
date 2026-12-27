use bytes::BytesMut;
use flate2::Decompress;

use crate::CompressionThreshold;
use crate::Decode;
use crate::VarInt;
use crate::frame::{FrameError, PacketFrame, decompress, inflate, read_data_length, split_frame};

#[derive(Default)]
pub struct PacketDecoder {
    buf: BytesMut,
    inflater: Option<Decompress>,
}

impl PacketDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn try_next_packet(
        &mut self,
        threshold: CompressionThreshold,
    ) -> Result<Option<PacketFrame>, FrameError> {
        let frame = match split_frame(&mut self.buf) {
            Ok(frame) => frame,
            Err(error) if error.is_incomplete() => return Ok(None),
            Err(error) => return Err(error),
        };
        let packet = decompress(frame, threshold, &mut self.inflater)?;

        let mut rest = &packet[..];
        let id = VarInt::decode(&mut rest)
            .map_err(|_| FrameError::MalformedId)?
            .0;
        let body = packet.slice(packet.len() - rest.len()..);

        Ok(Some(PacketFrame { id, body }))
    }

    pub fn queue_bytes(&mut self, bytes: BytesMut) {
        self.buf.unsplit(bytes);
    }

    pub fn take_capacity(&mut self) -> BytesMut {
        self.buf.split_off(self.buf.len())
    }

    pub fn reserve(&mut self, additional: usize) {
        self.buf.reserve(additional);
    }

    pub fn into_unread(self) -> BytesMut {
        self.buf
    }
}

#[derive(Default)]
pub struct PacketUnpacker {
    inflater: Option<Decompress>,
    packet: Vec<u8>,
}

impl PacketUnpacker {
    pub fn unpack<'a>(
        &'a mut self,
        frame: &'a [u8],
        packed_at: CompressionThreshold,
    ) -> Result<&'a [u8], FrameError> {
        let mut stream = frame;
        VarInt::decode(&mut stream).map_err(|_| FrameError::MalformedLength)?;
        if !packed_at.is_on() {
            return Ok(stream);
        }
        let len = read_data_length(&mut stream)?;
        if len == 0 {
            return Ok(stream);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::append_frame;

    const PACKET_ID: u8 = 0x2A;

    fn packet(len: usize) -> Vec<u8> {
        let mut packet: Vec<u8> = (0..len).map(|i| (i * 7 % 251) as u8).collect();
        packet[0] = PACKET_ID;
        packet
    }

    fn frame_of(packet: &[u8], threshold: i32) -> BytesMut {
        let mut framed = Vec::new();
        append_frame(
            &mut framed,
            packet,
            CompressionThreshold(threshold),
            &mut None,
        )
        .unwrap();
        BytesMut::from(&framed[..])
    }

    const OFF: CompressionThreshold = CompressionThreshold(-1);

    fn decoder(input: &[u8]) -> PacketDecoder {
        let mut decoder = PacketDecoder::new();
        decoder.queue_bytes(BytesMut::from(input));
        decoder
    }

    fn assert_decodes(decoder: &mut PacketDecoder, packet: &[u8]) {
        let frame = decoder.try_next_packet(OFF).unwrap().unwrap();
        assert_eq!(frame.id, i32::from(PACKET_ID));
        assert_eq!(&frame.body[..], &packet[1..]);
    }

    #[test]
    fn the_decoder_waits_for_more_bytes_on_an_incomplete_frame() {
        let packet = packet(40);
        let frame = frame_of(&packet, -1);
        let mut decoder = PacketDecoder::new();

        assert!(decoder.try_next_packet(OFF).unwrap().is_none());
        decoder.queue_bytes(BytesMut::from(&frame[..1]));
        assert!(decoder.try_next_packet(OFF).unwrap().is_none());
        decoder.queue_bytes(BytesMut::from(&frame[1..frame.len() / 2]));
        assert!(decoder.try_next_packet(OFF).unwrap().is_none());
        decoder.queue_bytes(BytesMut::from(&frame[frame.len() / 2..]));
        assert_decodes(&mut decoder, &packet);
        assert!(decoder.try_next_packet(OFF).unwrap().is_none());

        for input in [&[0x80, 0x80, 0x80, 0x01][..], &[0x00][..]] {
            for threshold in [-1, 256] {
                let mut decoder = self::decoder(input);
                assert!(
                    decoder
                        .try_next_packet(CompressionThreshold(threshold))
                        .is_err(),
                    "{input:?} at threshold {threshold}"
                );
            }
        }
    }

    #[test]
    fn an_empty_packet_is_refused() {
        let mut decoder = decoder(&[0x01, 0x00]);
        assert!(decoder.try_next_packet(CompressionThreshold(256)).is_err());
    }
}
