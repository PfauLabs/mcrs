use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSoundEntity;

use crate::common::encoded;

#[test]
fn a_sound_on_an_entity_writes_the_entity_the_volume_the_pitch_and_the_seed() {
    let body = [
        &[2, 3, 9][..],
        &4.0f32.to_be_bytes(),
        &0.5f32.to_be_bytes(),
        &(-7i64).to_be_bytes(),
    ]
    .concat();
    let mut reader = &body[..];
    let packet = ClientboundSoundEntity::decode(&mut reader).unwrap();
    assert!(reader.is_empty());
    assert_eq!(
        (packet.entity_id, packet.volume, packet.pitch, packet.seed),
        (VarInt(9), 4.0, 0.5, -7)
    );
    assert_eq!(encoded(&packet), body);
}
