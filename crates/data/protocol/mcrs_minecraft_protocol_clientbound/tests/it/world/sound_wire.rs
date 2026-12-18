use glam::DVec3;
use mcrs_minecraft_protocol::table::Decoded;
use mcrs_minecraft_protocol::{Decode, Encode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundSound, ClientboundSoundEntity};
use mcrs_minecraft_protocol_clientbound::sound::{SoundHolder, SoundSource};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::{self, ClientboundGamePacket};
use mcrs_minecraft_resource::ResourceLocationBuf;

fn encode_bytes(value: &impl Encode) -> Vec<u8> {
    let mut bytes = Vec::new();
    value.encode(&mut bytes).expect("encode");
    bytes
}

fn assert_sound_roundtrip(packet: &ClientboundSound) -> Vec<u8> {
    let bytes = encode_bytes(packet);
    let mut reader = bytes.as_slice();
    let decoded = ClientboundSound::decode(&mut reader).expect("decode sound");
    assert!(reader.is_empty());
    assert_eq!(&decoded, packet);

    let mut table_reader = bytes.as_slice();
    match game_clientbound::decode(ClientboundSound::ID, &mut table_reader).expect("table decode") {
        Decoded::Packet(ClientboundGamePacket::ClientboundSound(pkt)) => assert_eq!(&pkt, packet),
        other => panic!("expected ClientboundSound, got {other:?}"),
    }
    assert!(table_reader.is_empty());
    bytes
}

fn assert_sound_entity_roundtrip(packet: &ClientboundSoundEntity) {
    let bytes = encode_bytes(packet);
    let mut reader = bytes.as_slice();
    let decoded = ClientboundSoundEntity::decode(&mut reader).expect("decode entity sound");
    assert!(reader.is_empty());
    assert_eq!(&decoded, packet);

    let mut table_reader = bytes.as_slice();
    match game_clientbound::decode(ClientboundSoundEntity::ID, &mut table_reader)
        .expect("table decode entity sound")
    {
        Decoded::Packet(ClientboundGamePacket::ClientboundSoundEntity(pkt)) => {
            assert_eq!(&pkt, packet);
        }
        other => panic!("expected ClientboundSoundEntity, got {other:?}"),
    }
    assert!(table_reader.is_empty());
}

#[test]
fn clientbound_sound_and_sound_entity_roundtrip_registry_and_direct() {
    let reg_sound = ClientboundSound {
        sound: SoundHolder::Registry(42),
        source: SoundSource::Weather,
        x: 100,
        y: 512,
        z: -200,
        volume: 10_000.0,
        pitch: 0.9,
        seed: 0x1234_5678_9abc_def0,
    };
    let reg_bytes = assert_sound_roundtrip(&reg_sound);
    assert_eq!(reg_bytes[0], 43);
    assert_eq!(reg_bytes[1], 3);
    assert_eq!(reg_sound.position(), DVec3::new(12.5, 64.0, -25.0));

    let direct_no_range = ClientboundSound {
        sound: SoundHolder::Direct {
            location: ResourceLocationBuf::read("minecraft:entity.lightning_bolt.thunder")
                .expect("valid rl"),
            fixed_range: None,
        },
        source: SoundSource::Ambient,
        x: -16,
        y: 8,
        z: 24,
        volume: 1.0,
        pitch: 1.0,
        seed: -99,
    };
    let direct_bytes = assert_sound_roundtrip(&direct_no_range);
    assert_eq!(direct_bytes[0], 0);

    assert_sound_roundtrip(&ClientboundSound {
        sound: SoundHolder::Direct {
            location: ResourceLocationBuf::read("minecraft:custom.bell").expect("valid rl"),
            fixed_range: Some(64.0),
        },
        source: SoundSource::Blocks,
        x: 0,
        y: 0,
        z: 0,
        volume: 0.75,
        pitch: 1.25,
        seed: 7,
    });

    assert_sound_entity_roundtrip(&ClientboundSoundEntity {
        sound: SoundHolder::Registry(7),
        source: SoundSource::Players,
        entity_id: VarInt(99),
        volume: 1.0,
        pitch: 0.85,
        seed: 42,
    });

    assert_sound_entity_roundtrip(&ClientboundSoundEntity {
        sound: SoundHolder::Direct {
            location: ResourceLocationBuf::read("minecraft:entity.player.hurt").expect("valid rl"),
            fixed_range: Some(32.0),
        },
        source: SoundSource::Hostile,
        entity_id: VarInt(1234),
        volume: 0.9,
        pitch: 1.1,
        seed: -1,
    });

    assert_sound_sources_and_invalid_tags();
}

fn assert_sound_sources_and_invalid_tags() {
    let sources = [
        (SoundSource::Master, 0),
        (SoundSource::Music, 1),
        (SoundSource::Records, 2),
        (SoundSource::Weather, 3),
        (SoundSource::Blocks, 4),
        (SoundSource::Hostile, 5),
        (SoundSource::Neutral, 6),
        (SoundSource::Players, 7),
        (SoundSource::Ambient, 8),
        (SoundSource::Voice, 9),
        (SoundSource::Ui, 10),
    ];
    for (source, expected_id) in sources {
        let raw = encode_bytes(&source);
        assert_eq!(raw, encode_bytes(&VarInt(expected_id)));
        let mut r = raw.as_slice();
        assert_eq!(SoundSource::decode(&mut r).expect("decode source"), source);
        assert!(r.is_empty());
    }
    for invalid_source in [-1, 11, 99] {
        let raw = encode_bytes(&VarInt(invalid_source));
        assert!(SoundSource::decode(&mut raw.as_slice()).is_err());
    }
    for invalid_holder in [-1, 65_537, i32::MAX] {
        let raw = encode_bytes(&VarInt(invalid_holder));
        assert!(SoundHolder::decode(&mut raw.as_slice()).is_err());
    }
}
