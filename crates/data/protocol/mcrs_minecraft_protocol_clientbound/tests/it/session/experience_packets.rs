use crate::common::encoded;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::table::Decoded;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetExperience;
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::{self, ClientboundGamePacket};
use mcrs_minecraft_wire::{Decode, VarInt};

#[test]
fn set_experience_round_trips_in_progress_level_total_wire_order() {
    let packet = ClientboundSetExperience {
        experience_progress: 0.5,
        experience_level: VarInt(12),
        total_experience: VarInt(300),
    };
    let bytes = encoded(&packet);
    assert_eq!(bytes, [0x3F, 0x00, 0x00, 0x00, 0x0C, 0xAC, 0x02]);

    let mut reader = bytes.as_slice();
    let decoded = ClientboundSetExperience::decode(&mut reader).unwrap();
    assert!(reader.is_empty());
    assert_eq!(decoded, packet);

    let mut table_reader = bytes.as_slice();
    match game_clientbound::decode(ClientboundSetExperience::ID, &mut table_reader).unwrap() {
        Decoded::Packet(ClientboundGamePacket::ClientboundSetExperience(decoded)) => {
            assert_eq!(decoded, packet);
        }
        other => panic!("expected ClientboundSetExperience, got {other:?}"),
    }
    assert!(table_reader.is_empty());
}
