use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_protocol::client_information::{
    ChatMode, ClientInformation, DisplayedSkinParts, ParticleStatus,
};
use mcrs_minecraft_protocol::{Decode, Encode};

use crate::encoded;

const BYTES: [u8; 14] = [5, b'd', b'e', b'_', b'd', b'e', 200, 1, 0, 0x41, 0, 1, 0, 2];

fn information() -> ClientInformation<'static> {
    ClientInformation {
        locale: "de_de",
        view_distance: 200,
        chat_mode: ChatMode::CommandsOnly,
        chat_colors: false,
        displayed_skin_parts: DisplayedSkinParts::from_bits(0x41),
        main_arm: MainArm::Left,
        enable_text_filtering: true,
        allow_server_listings: false,
        particle_status: ParticleStatus::Minimal,
    }
}

#[test]
fn client_information_writes_its_fields_in_order() {
    assert_eq!(encoded(&information()), BYTES);
    let mut reader = &BYTES[..];
    assert_eq!(
        ClientInformation::decode(&mut reader).unwrap(),
        information()
    );
    assert!(reader.is_empty());
}

#[test]
fn client_information_is_refused_when_cut_short_or_out_of_range() {
    for length in 0..BYTES.len() {
        assert!(
            ClientInformation::decode(&mut &BYTES[..length]).is_err(),
            "cut at {length}"
        );
    }
    for (at, value) in [(7, 3), (10, 2), (13, 3)] {
        let mut bytes = BYTES;
        bytes[at] = value;
        assert!(
            ClientInformation::decode(&mut &bytes[..]).is_err(),
            "byte {at} = {value}"
        );
    }
}

#[test]
fn chat_modes_and_particle_statuses_are_numbered_from_zero() {
    for (byte, mode, name) in [
        (0, ChatMode::Enabled, r#""enabled""#),
        (1, ChatMode::CommandsOnly, r#""commands_only""#),
        (2, ChatMode::Hidden, r#""hidden""#),
    ] {
        assert_eq!(encoded(&mode), [byte]);
        assert_eq!(ChatMode::decode(&mut &[byte][..]).unwrap(), mode);
        assert_eq!(serde_json::to_string(&mode).unwrap(), name);
        assert_eq!(serde_json::from_str::<ChatMode>(name).unwrap(), mode);
    }
    for (byte, status) in [
        (0, ParticleStatus::All),
        (1, ParticleStatus::Decreased),
        (2, ParticleStatus::Minimal),
    ] {
        assert_eq!(encoded(&status), [byte]);
        assert_eq!(ParticleStatus::decode(&mut &[byte][..]).unwrap(), status);
    }
}

#[test]
fn each_skin_part_is_one_bit_of_one_byte() {
    let none = DisplayedSkinParts::new();
    for (bit, parts) in [
        (0x01, none.with_cape(true)),
        (0x02, none.with_jacket(true)),
        (0x04, none.with_left_sleeve(true)),
        (0x08, none.with_right_sleeve(true)),
        (0x10, none.with_left_pants_leg(true)),
        (0x20, none.with_right_pants_leg(true)),
        (0x40, none.with_hat(true)),
    ] {
        let mut bytes = Vec::new();
        parts.encode(&mut bytes).unwrap();
        assert_eq!(bytes, [bit]);
        assert_eq!(
            DisplayedSkinParts::decode(&mut &[bit][..]).unwrap(),
            parts,
            "{bit:#04x}"
        );
    }
    let unnamed = DisplayedSkinParts::decode(&mut &[0x80][..]).unwrap();
    assert_eq!(encoded(&unnamed), [0x80]);
}

#[test]
fn skin_parts_serialize_as_their_byte() {
    let parts = DisplayedSkinParts::from_bits(0x41);
    assert_eq!(serde_json::to_string(&parts).unwrap(), "65");
    assert_eq!(
        serde_json::from_str::<DisplayedSkinParts>("65").unwrap(),
        parts
    );
}
