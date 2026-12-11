use mcrs_minecraft_protocol::packets::table::Decoded;
use mcrs_minecraft_protocol_serverbound::table::game_serverbound;

#[test]
fn a_typed_id_decodes_to_its_packet() {
    let table = &game_serverbound::TABLE;
    let id = table.names.iter().position(|n| *n == "keep_alive").unwrap() as i32;
    let body = 7i64.to_be_bytes();
    let mut r = &body[..];
    match game_serverbound::decode(id, &mut r).unwrap() {
        Decoded::Packet(game_serverbound::ServerboundGamePacket::Base(
            mcrs_minecraft_protocol::packets::table::game_serverbound::ServerboundGamePacket::ServerboundKeepAlive(alive),
        )) => {
            assert_eq!(alive.0.payload, 7);
        }
        other => panic!("not the keep alive packet: {other:?}"),
    }
    assert!(r.is_empty());
}

#[test]
fn a_named_row_is_known_and_its_body_is_discarded() {
    let table = &game_serverbound::TABLE;
    let row = table
        .names
        .iter()
        .position(|name| !table.typed.contains(name))
        .expect("a game_serverbound row without a structure");
    let body = [1u8, 2, 3, 4];
    let mut r = &body[..];
    match game_serverbound::decode(row as i32, &mut r).unwrap() {
        Decoded::NotImplemented(name) => assert_eq!(name, table.names[row]),
        other => panic!("not a known but unimplemented row: {other:?}"),
    }
    assert!(r.is_empty());
}

#[test]
fn an_id_outside_the_table_is_unknown() {
    let rows = game_serverbound::TABLE.names.len() as i32;
    for id in [-1, rows, rows + 1, i32::MAX, i32::MIN] {
        let body = [9u8, 9];
        let mut r = &body[..];
        match game_serverbound::decode(id, &mut r).unwrap() {
            Decoded::Unknown(unknown) => assert_eq!(unknown, id),
            other => panic!("id {id} is not unknown: {other:?}"),
        }
        assert_eq!(r.len(), 2, "an unknown id leaves the body alone");
    }
}

#[test]
fn a_truncated_typed_body_is_an_error_naming_the_packet() {
    let table = &game_serverbound::TABLE;
    let id = table.names.iter().position(|n| *n == "keep_alive").unwrap() as i32;
    let body = 7i64.to_be_bytes();
    let mut r = &body[..3];
    let error = game_serverbound::decode(id, &mut r).unwrap_err();
    assert!(format!("{error:#}").contains("keep_alive"), "{error:#}");
}

#[test]
fn a_deeply_nested_click_action_payload_is_refused_and_does_not_overflow() {
    let table = &game_serverbound::TABLE;
    let id = table
        .names
        .iter()
        .position(|n| *n == "custom_click_action")
        .unwrap() as i32;
    let mut tag = vec![9u8];
    for _ in 0..4000 {
        tag.extend_from_slice(&[9, 0, 0, 0, 1]);
    }
    tag.extend_from_slice(&[0, 0, 0, 0, 0]);
    assert!(tag.len() < 65536);
    let mut body = vec![3u8];
    body.extend_from_slice(b"a:b");
    body.extend_from_slice(&[(tag.len() & 0x7f) as u8 | 0x80, (tag.len() >> 7) as u8]);
    body.extend_from_slice(&tag);
    let mut r = &body[..];
    let error = game_serverbound::decode(id, &mut r).unwrap_err();
    assert!(
        format!("{error:#}").contains("custom_click_action"),
        "{error:#}"
    );
}
