use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_stack_fixtures::raw_text;
use mcrs_minecraft_protocol::{Decode, Encode};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;

fn encoded(value: &impl Encode) -> Vec<u8> {
    let mut buf = Vec::new();
    value.encode(&mut buf).expect("encode");
    buf
}

#[test]
fn every_decoder_stops_after_its_own_bytes() {
    {
        let content = Text::text("hello");
        let packet = ClientboundSystemChatPacket {
            content: raw_text(&content).expect("the text encodes"),
            overlay: true,
        };

        let buf = encoded(&packet);
        let mut r: &[u8] = &buf;
        let decoded = ClientboundSystemChatPacket::decode(&mut r).expect("decode system chat");
        assert!(
            r.is_empty(),
            "the text field swallowed the overlay flag ({} bytes left)",
            r.len()
        );
        assert_eq!(decoded.content, packet.content);
        assert!(decoded.overlay, "overlay flag was not decoded");
        assert_eq!(encoded(&decoded), buf);
    }
}
