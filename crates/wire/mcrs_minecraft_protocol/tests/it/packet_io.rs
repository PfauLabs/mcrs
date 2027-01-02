use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol::handshake::ServerboundHandshake;
use mcrs_minecraft_protocol::{
    CompressionThreshold, EncodedBody, Packet, PacketDecoder, PacketEncoder, WritePacket,
};
use mcrs_minecraft_wire::Encode;

use crate::encoded;

#[test]
fn an_encoded_body_goes_out_unchanged_behind_the_id_of_its_packet() {
    let body = [9, 8, 7];
    let packet = EncodedBody::<ServerboundHandshake>::new(&body);
    assert_eq!(encoded(&packet), body);

    let mut with_id = Vec::new();
    packet.encode_with_id(&mut with_id).unwrap();
    assert_eq!(with_id, [ServerboundHandshake::ID as u8, 9, 8, 7]);

    assert_eq!(
        format!("{packet:?}"),
        format!("{} (3 bytes)", ServerboundHandshake::NAME)
    );
}

struct Sink {
    fails: bool,
    written: Vec<Vec<u8>>,
}

impl WritePacket for Sink {
    type Error = &'static str;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), Self::Error>
    where
        P: Packet + Encode,
    {
        let mut bytes = Vec::new();
        packet.encode_with_id(&mut bytes).map_err(|_| "encode")?;
        self.written.push(bytes);
        if self.fails { Err("closed") } else { Ok(()) }
    }
}

#[test]
fn write_packet_tries_once_and_keeps_a_failure_to_itself() {
    for fails in [false, true] {
        let mut sink = Sink {
            fails,
            written: Vec::new(),
        };
        sink.write_packet(&EncodedBody::<ServerboundHandshake>::new(&[1]));
        assert_eq!(sink.written, [[ServerboundHandshake::ID as u8, 1]]);
    }
}

#[test]
fn bytes_read_into_the_spare_capacity_of_a_decoder_join_what_it_holds() {
    let mut encoder = PacketEncoder::new();
    encoder
        .append_encoded(&[0x2a, 1, 2, 3], CompressionThreshold::default())
        .unwrap();
    let wire = encoder.take();

    let mut decoder = PacketDecoder::new();
    let (first, rest) = wire.split_at(2);
    for part in [first, rest] {
        assert_eq!(
            decoder
                .try_next_packet(CompressionThreshold::default())
                .unwrap()
                .map(|frame| frame.id),
            None
        );
        decoder.reserve(1024);
        let mut spare = decoder.take_capacity();
        assert_eq!(spare, BytesMut::new());
        assert!(spare.capacity() >= 1024, "{}", spare.capacity());
        spare.extend_from_slice(part);
        decoder.queue_bytes(spare);
    }

    let PacketFrame { id, body } = decoder
        .try_next_packet(CompressionThreshold::default())
        .unwrap()
        .unwrap();
    assert_eq!((id, &body[..]), (0x2a, &[1, 2, 3][..]));
    assert_eq!(decoder.into_unread(), BytesMut::new());
}
