use std::borrow::Cow;

use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::{Bounded, Decode};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerInfoUpdate;
use mcrs_minecraft_protocol_clientbound::player_list::{PlayerListActions, PlayerListEntry};
use mcrs_minecraft_protocol_field::player::ChatSession;
use mcrs_minecraft_text::RawText;
use uuid::Uuid;

use crate::common::encoded;

const ID: [u8; 16] = [7; 16];
const NAME_TAG: [u8; 4] = [8, 0, 1, b'x'];

fn full_entry() -> PlayerListEntry<'static> {
    PlayerListEntry {
        player_uuid: Uuid::from_bytes(ID),
        username: "bob",
        properties: Cow::Owned(vec![Property {
            name: "n".to_owned(),
            value: "v".to_owned(),
            signature: None,
        }]),
        chat_session: Some(ChatSession {
            session_id: Uuid::from_bytes([9; 16]),
            expires_at: 0x0102,
            public_key: Bounded(&[1, 2][..]),
            key_signature: Bounded(&[3][..]),
        }),
        listed: true,
        ping: 300,
        game_mode: GameMode::Creative,
        display_name: Some(RawText::decode(&mut &NAME_TAG[..]).unwrap()),
        list_order: -1,
        show_hat: true,
    }
}

fn blank_entry() -> PlayerListEntry<'static> {
    PlayerListEntry {
        player_uuid: Uuid::from_bytes(ID),
        ..PlayerListEntry::default()
    }
}

struct Action {
    bit: u8,
    bytes: Vec<u8>,
    set: fn(&mut PlayerListEntry<'static>),
}

fn actions() -> [Action; 8] {
    let session = [
        &[1][..],
        &[9; 16],
        &[0, 0, 0, 0, 0, 0, 0x01, 0x02],
        &[2, 1, 2],
        &[1, 3],
    ]
    .concat();
    [
        Action {
            bit: 0x01,
            bytes: vec![3, b'b', b'o', b'b', 1, 1, b'n', 1, b'v', 0],
            set: |entry| {
                let full = full_entry();
                entry.username = full.username;
                entry.properties = full.properties;
            },
        },
        Action {
            bit: 0x02,
            bytes: session,
            set: |entry| entry.chat_session = full_entry().chat_session,
        },
        Action {
            bit: 0x04,
            bytes: vec![1],
            set: |entry| entry.game_mode = GameMode::Creative,
        },
        Action {
            bit: 0x08,
            bytes: vec![1],
            set: |entry| entry.listed = true,
        },
        Action {
            bit: 0x10,
            bytes: vec![0xac, 0x02],
            set: |entry| entry.ping = 300,
        },
        Action {
            bit: 0x20,
            bytes: [&[1][..], &NAME_TAG].concat(),
            set: |entry| entry.display_name = full_entry().display_name,
        },
        Action {
            bit: 0x40,
            bytes: vec![0xff, 0xff, 0xff, 0xff, 0x0f],
            set: |entry| entry.list_order = -1,
        },
        Action {
            bit: 0x80,
            bytes: vec![1],
            set: |entry| entry.show_hat = true,
        },
    ]
}

fn assert_wire(
    actions: u8,
    sent: PlayerListEntry<'static>,
    bytes: &[u8],
    read: &[PlayerListEntry],
) {
    let packet = ClientboundPlayerInfoUpdate {
        actions: PlayerListActions::from_bits(actions),
        entries: vec![sent; read.len()].into(),
    };
    assert_eq!(encoded(&packet), bytes, "actions {actions:#04x}");

    let mut reader = bytes;
    let decoded = ClientboundPlayerInfoUpdate::decode(&mut reader).unwrap();
    assert!(reader.is_empty(), "actions {actions:#04x}");
    assert_eq!(decoded.actions.into_bits(), actions);
    assert_eq!(
        format!("{:?}", decoded.entries.as_ref()),
        format!("{read:?}"),
        "actions {actions:#04x}"
    );
}

#[test]
fn each_action_writes_and_reads_only_its_own_fields() {
    for action in actions() {
        let bytes = [&[action.bit, 1][..], &ID, &action.bytes].concat();
        let mut read = blank_entry();
        (action.set)(&mut read);
        assert_wire(action.bit, full_entry(), &bytes, &[read]);
    }
}

#[test]
fn all_actions_write_their_fields_from_the_lowest_bit_up_for_each_entry() {
    let row = actions()
        .into_iter()
        .fold(ID.to_vec(), |row, action| [row, action.bytes].concat());
    let bytes = [&[0xff, 2][..], &row, &row].concat();
    assert_wire(0xff, full_entry(), &bytes, &[full_entry(), full_entry()]);
}

#[test]
fn an_update_with_no_action_carries_only_the_players() {
    let bytes = [&[0, 1][..], &ID].concat();
    assert_wire(0, full_entry(), &bytes, &[blank_entry()]);
    assert_wire(0xff, full_entry(), &[0xff, 0], &[]);
}

#[test]
fn an_update_shorter_than_its_count_is_refused() {
    for bytes in [
        &[][..],
        &[0x08],
        &[0x08, 1],
        &[0x00, 2, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7],
        &[0x00, 0xff, 0xff, 0xff, 0xff, 0x07],
        &[0x00, 0xff, 0xff, 0xff, 0xff, 0x0f],
    ] {
        assert!(
            ClientboundPlayerInfoUpdate::decode(&mut &bytes[..]).is_err(),
            "{bytes:02x?}"
        );
    }
}
